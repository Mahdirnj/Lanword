use crate::{
    files,
    local_test::LocalTest,
    model::*,
    rooms,
    storage::Store,
    transport::{self, Channel},
};
use if_addrs::{IfAddr, Ifv4Addr};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

pub mod health;
mod workers;
use crate::alerts::{self, Sound};
#[cfg(windows)]
pub use health::watch_power;
use tokio::sync::Notify;
const VERSION: &str = "Lanword/1";
const EXPIRY: Duration = Duration::from_secs(8);

#[derive(Clone, Serialize, Deserialize)]
struct Beacon {
    protocol: String,
    contact: Contact,
    presence: Presence,
    port: u16,
    #[serde(default)]
    running: Option<bool>,
    #[serde(default)]
    managed_rooms: bool,
    #[serde(default)]
    actions: bool,
}

#[derive(Clone)]
pub struct Peer {
    pub contact: Contact,
    pub presence: Presence,
    pub address: SocketAddr,
    pub shared_chats: bool,
    pub managed_rooms: bool,
    actions: bool,
    seen: Instant,
    retrying: Arc<AtomicBool>,
    wake: Arc<Notify>,
    pending_typing: Option<(Instant, bool)>,
}

#[tauri::command]
pub fn set_typing(state: tauri::State<'_, Arc<Lanword>>, peer: String, typing: bool) {
    if let Some(target) = state.peers.lock().unwrap().get_mut(&peer) {
        target.pending_typing = Some((Instant::now(), typing));
        target.wake.notify_one();
    }
}

pub struct Lanword {
    pub network: NetworkSettings,
    pub local_test: Option<LocalTest>,
    pub store: Mutex<Store>,
    pub peers: Mutex<HashMap<String, Peer>>,
    pub typing: Mutex<HashMap<String, Instant>>,
    pub active: Mutex<HashMap<String, String>>,
    pub network_error: Mutex<Option<String>>,
    pub stopping: AtomicBool,
    pub id: String,
    pub username: String,
    outbound: tokio::sync::Semaphore,
    downloads: Notify,
    last_recovery: Mutex<Option<i64>>,
    profile_version: AtomicUsize,
    private: Vec<u8>,
}

impl Lanword {
    pub fn new(store: Store, local_test: Option<LocalTest>) -> Result<Self> {
        let identity = match store.config("identity")? {
            Some(key) if key.len() == 64 => key,
            Some(_) => return Err("Lanword identity has an invalid length".into()),
            None => {
                let keys = transport::identity()?;
                let mut key = keys.private;
                key.extend(keys.public);
                store.put("identity", &key)?;
                key
            }
        };
        let mut network = store.settings()?.network;
        if let Some(test) = local_test {
            network.udp = test.udp().port();
            network.tcp = test.tcp().port();
        }
        Ok(Self {
            network,
            local_test,
            store: Mutex::new(store),
            peers: Mutex::new(HashMap::new()),
            typing: Mutex::new(HashMap::new()),
            active: Mutex::new(HashMap::new()),
            network_error: Mutex::new(None),
            stopping: AtomicBool::new(false),
            id: hex::encode(&identity[32..]),
            username: std::env::var("USERNAME").unwrap_or_default(),
            outbound: tokio::sync::Semaphore::new(12),
            downloads: Notify::new(),
            last_recovery: Mutex::new(None),
            profile_version: AtomicUsize::new(1),
            private: identity[..32].to_vec(),
        })
    }

    fn profile(&self, photo: bool) -> Result<(Contact, Settings)> {
        let settings = self.store.lock().unwrap().settings()?;
        let contact = Contact {
            personal: if photo {
                settings.personal.clone()
            } else {
                Personal::default()
            },
            id: self.id.clone(),
            name: settings.name.clone(),
            username: self.username.clone(),
            avatar: settings.avatar,
            photo: if photo { settings.photo.clone() } else { None },
        };
        Ok((contact, settings))
    }

    fn available(&self) -> bool {
        !self.stopping.load(Ordering::Relaxed)
            && self
                .profile(false)
                .is_ok_and(|(contact, _)| !contact.name.is_empty())
    }

    pub fn reachable_peers(&self) -> HashMap<String, Peer> {
        self.peers
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, peer)| peer.seen.elapsed() < EXPIRY)
            .map(|(id, peer)| (id.clone(), peer.clone()))
            .collect()
    }

    pub fn transfer_changed(&self, app: &AppHandle, peer: &str, id: uuid::Uuid, outgoing: bool) {
        let room = self
            .store
            .lock()
            .unwrap()
            .connection
            .query_row(
                "SELECT room FROM messages WHERE peer=?1 AND id=?2 AND outgoing=?3",
                params![peer, id, outgoing],
                |r| r.get::<_, Option<String>>(0),
            )
            .ok()
            .flatten();
        let _ = app.emit("lanword-change", room.as_deref().unwrap_or(peer));
    }

    pub fn wake(&self, id: &str) {
        if let Some(peer) = self.peers.lock().unwrap().get(id) {
            peer.wake.notify_one();
        }
    }

    pub fn wake_all(&self) {
        for peer in self.peers.lock().unwrap().values() {
            peer.wake.notify_one();
        }
    }

    pub fn profile_changed(&self) {
        self.profile_version.fetch_add(1, Ordering::Relaxed);
        self.wake_all();
    }

    pub fn stop(&self) {
        self.stopping.store(true, Ordering::Relaxed);
        self.wake_all();
        self.downloads.notify_one();
    }
}

fn interfaces() -> Vec<Ifv4Addr> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|interface| match interface.addr {
            IfAddr::V4(address) if private(address.ip) && address.broadcast.is_some() => {
                Some(address)
            }
            _ => None,
        })
        .collect()
}

fn private(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local()
}

fn on_link(ip: IpAddr, interfaces: &[Ifv4Addr]) -> bool {
    let IpAddr::V4(ip) = ip else { return false };
    private(ip)
        && interfaces.iter().any(|local| {
            let mask = u32::from(local.netmask);
            mask != 0 && u32::from(ip) & mask == u32::from(local.ip) & mask
        })
}

fn discover(app: AppHandle, state: &Arc<Lanword>, socket: UdpSocket, port: u16) -> Result<()> {
    socket.set_read_timeout(Some(Duration::from_millis(250)))?;
    let mut buffer = [0; 4096];
    let mut last = Instant::now() - Duration::from_secs(10);
    let mut previous = Vec::new();
    let mut profile = state.profile(false)?;
    let mut version = 0;
    let mut known = HashMap::new();
    let mut started = Instant::now();
    let mut tick = now();
    let mut changed = false;
    let mut links = if state.local_test.is_none() {
        interfaces()
    } else {
        Vec::new()
    };
    loop {
        let time = now();
        if health::RESUMED.swap(false, Ordering::Relaxed) || time.saturating_sub(tick) > 5000 {
            state.recover();
            previous.clear();
            known.clear();
            started = Instant::now();
            changed = true;
        }
        tick = time;
        let current = state.profile_version.load(Ordering::Relaxed);
        if current != version || last.elapsed() >= Duration::from_secs(2) {
            profile = state.profile(false)?;
            version = current;
        }
        let (contact, settings) = &profile;
        let running = !state.stopping.load(Ordering::Relaxed);
        let presence = if !running {
            Presence::Offline
        } else {
            settings.presence
        };
        let visible = !contact.name.is_empty();
        let beacon = Beacon {
            protocol: VERSION.into(),
            contact: contact.clone(),
            presence,
            port,
            running: Some(running),
            managed_rooms: true,
            actions: true,
        };
        let frame = serde_json::to_vec(&beacon)?;
        if last.elapsed() >= Duration::from_secs(2) || frame != previous {
            if state.local_test.is_none() {
                links = interfaces();
            }
            if visible {
                if let Some(local_test) = state.local_test {
                    let _ = socket.send_to(&frame, local_test.peer().udp());
                }
                for interface in &links {
                    if let (Some(broadcast), Ok(sender)) =
                        (interface.broadcast, UdpSocket::bind((interface.ip, 0)))
                    {
                        let _ = sender.set_broadcast(true);
                        let _ = sender.send_to(&frame, (broadcast, state.network.udp));
                    }
                }
            }
            if state
                .store
                .lock()
                .unwrap()
                .connection
                .execute(
                    "UPDATE preferences SET muted=0 WHERE muted>1 AND muted<=?1",
                    [now()],
                )
                .unwrap_or(0)
                > 0
            {
                changed = true;
            }
            previous = frame;
            last = Instant::now();
            state.peers.lock().unwrap().retain(|_, peer| {
                let keep = peer.seen.elapsed() < EXPIRY
                    && state.local_test.map_or_else(
                        || on_link(peer.address.ip(), &links),
                        |test| peer.address == test.peer().tcp(),
                    );
                if !keep {
                    peer.wake.notify_one();
                    changed = true;
                }
                keep
            });
            let mut typing = state.typing.lock().unwrap();
            let count = typing.len();
            typing.retain(|_, at| at.elapsed() < Duration::from_secs(5));
            changed |= typing.len() != count;
        }
        if changed {
            let peers = state.reachable_peers();
            if started.elapsed() > Duration::from_secs(4) {
                alerts::presence_changes(&app, state, &known, &peers);
            }
            known = peers;
            let _ = app.emit("lanword-change", "directory");
            changed = false;
        }
        if state.stopping.load(Ordering::Relaxed) {
            return Ok(());
        }
        let Ok((length, sender)) = socket.recv_from(&mut buffer) else {
            continue;
        };
        if !state.local_test.map_or_else(
            || on_link(sender.ip(), &links),
            |test| sender == test.peer().udp(),
        ) {
            continue;
        }
        let Ok(beacon) = serde_json::from_slice::<Beacon>(&buffer[..length]) else {
            continue;
        };
        if beacon.protocol != VERSION
            || !valid_peer(&beacon.contact.id)
            || beacon.contact.id == state.id
            || beacon.port == 0
            || state
                .local_test
                .is_some_and(|test| beacon.port != test.peer().tcp().port())
            || !valid_contact(&beacon.contact)
        {
            continue;
        }
        let mut peers = state.peers.lock().unwrap();
        if !beacon
            .running
            .unwrap_or(beacon.presence != Presence::Offline)
        {
            if peers
                .get(&beacon.contact.id)
                .is_some_and(|peer| peer.address.ip() == sender.ip())
            {
                if let Some(old) = peers.remove(&beacon.contact.id) {
                    old.wake.notify_one();
                    changed = true;
                }
            }
        } else {
            let mut contact = beacon.contact;
            contact.photo = None;
            let address = SocketAddr::new(sender.ip(), beacon.port);
            let old = peers.get(&contact.id);
            changed = old.is_none_or(|p| {
                p.presence != beacon.presence
                    || p.address != address
                    || p.contact.name != contact.name
                    || p.contact.avatar != contact.avatar
                    || p.shared_chats != (beacon.running == Some(true))
                    || p.managed_rooms != beacon.managed_rooms
            });
            let retrying = old.map(|p| p.retrying.clone()).unwrap_or_default();
            let pending_typing = old.and_then(|p| p.pending_typing);
            let wake = if let Some(p) = old {
                if p.address != address || p.actions != beacon.actions {
                    p.wake.notify_one();
                }
                p.wake.clone()
            } else {
                let wake = Arc::new(Notify::new());
                tauri::async_runtime::spawn(workers::sender(
                    app.clone(),
                    state.clone(),
                    contact.id.clone(),
                    wake.clone(),
                ));
                state.downloads.notify_one();
                wake
            };
            peers.insert(
                contact.id.clone(),
                Peer {
                    contact,
                    presence: beacon.presence,
                    address,
                    wake,
                    retrying,
                    shared_chats: beacon.running == Some(true),
                    managed_rooms: beacon.managed_rooms,
                    actions: beacon.actions,
                    seen: Instant::now(),
                    pending_typing,
                },
            );
        }
    }
}

fn valid_contact(contact: &Contact) -> bool {
    !contact.name.trim().is_empty()
        && contact.name.len() <= 240
        && contact.username.len() <= 512
        && contact.personal.valid()
        && contact.avatar < 6
        && contact.photo.as_ref().is_none_or(|photo| {
            photo.len() <= 32_000 && photo.starts_with("data:image/jpeg;base64,")
        })
}

fn connect(state: &Lanword, peer: &Peer) -> Result<Channel> {
    if !state.available()
        || peer.seen.elapsed() >= EXPIRY
        || !state.local_test.map_or_else(
            || on_link(peer.address.ip(), &interfaces()),
            |test| peer.address == test.peer().tcp(),
        )
    {
        return Err("peer unavailable".into());
    }
    Channel::connect(
        TcpStream::connect_timeout(
            &peer.address,
            Duration::from_millis(state.network.timeout_ms.into()),
        )?,
        &state.private,
        Some(&peer.contact.id),
    )
}

fn notify(
    app: &AppHandle,
    state: &Lanword,
    peer: &str,
    author: Option<&str>,
    file: bool,
    text: &str,
) -> Result<()> {
    let settings = state.store.lock().unwrap().settings()?;
    // Focus queries may wait on the window thread, which also handles read receipts.
    let active = state.active.lock().unwrap().clone();
    let focused = active.iter().any(|(label, id)| {
        id == peer
            && app
                .get_webview_window(label)
                .is_some_and(|window| window.is_focused().unwrap_or(false))
    });
    if (focused && peer != rooms::PUBLIC) || alerts::muted(state, peer) {
        return Ok(());
    }
    let sound = if file {
        Sound::IncomingFile
    } else if peer == rooms::PUBLIC {
        Sound::PublicMessage
    } else {
        Sound::IncomingMessage
    };
    alerts::play(&settings, sound);
    if focused || (settings.presence == Presence::Busy && !settings.notify_when_busy) {
        return Ok(());
    }
    let fa = matches!(settings.language, Language::Fa);
    let body = if file {
        if fa {
            "پیشنهاد دریافت فایل"
        } else {
            "New file offer"
        }
        .into()
    } else if settings.private_notifications {
        if fa {
            "پیام جدید"
        } else {
            "New message"
        }
        .into()
    } else {
        text.chars().take(160).collect::<String>()
    };
    let sender = match author {
        Some(name) => name.to_owned(),
        None => state
            .store
            .lock()
            .unwrap()
            .connection
            .query_row(
                "SELECT json_extract(profile, '$.name') FROM contacts WHERE id=?1",
                [peer],
                |row| row.get::<_, String>(0),
            )
            .unwrap_or_else(|_| "Lanword".into()),
    };
    let title = if peer == rooms::PUBLIC {
        format!(
            "{sender} · {}",
            if fa {
                "گفت‌وگوی عمومی"
            } else {
                "Public chat"
            }
        )
    } else {
        sender
    };
    if !settings.disable_message_banners {
        let _ = app.emit("lanword-banner", (peer, &title, &body));
    }
    if !alerts::notifications(&settings) {
        return Ok(());
    }
    #[cfg(windows)]
    if crate::desktop::toast(app, peer, &title, &body, fa).is_ok() {
        return Ok(());
    }
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()?;
    Ok(())
}

fn handle(app: Option<&AppHandle>, state: &Lanword, stream: TcpStream) -> Result<()> {
    let mut channel = Channel::connect(stream, &state.private, None)?;
    let peer = channel.peer.clone();
    while let Some(packet) = channel.next_packet()? {
        if !state.available() {
            return Ok(());
        }
        match packet {
            Packet::Profile => channel.send(&Packet::Contact(state.profile(true)?.0))?,
            Packet::Contact(contact) if contact.id == peer && valid_contact(&contact) => {
                state.store.lock().unwrap().contact(&contact)?;
                if let Some(app) = app {
                    let _ = app.emit("lanword-change", "directory");
                }
                channel.send(&Packet::Ack)?;
            }
            Packet::Typing(typing) => {
                let changed = {
                    // An authenticated connection can arrive before the first presence beacon.
                    let mut indicators = state.typing.lock().unwrap();
                    if typing {
                        indicators.insert(peer.clone(), Instant::now()).is_none()
                    } else {
                        indicators.remove(&peer).is_some()
                    }
                };
                if let Some(app) = app.filter(|_| changed) {
                    let _ = app.emit("lanword-change", "directory");
                }
                channel.send(&Packet::Ack)?;
            }
            Packet::Message {
                id,
                text,
                file,
                reply,
            } => {
                if text.len() > TEXT_LIMIT
                    || (text.trim().is_empty() && file.is_none())
                    || file.as_ref().is_some_and(|f| {
                        f.name.is_empty()
                            || f.name.len() > 512
                            || f.mime.len() > 100
                            || f.size > FILE_LIMIT
                    })
                {
                    return Err("invalid message".into());
                }
                let message = Message {
                    id,
                    peer: peer.clone(),
                    outgoing: false,
                    text,
                    time: now(),
                    delivery: "delivered".into(),
                    transfer: file.as_ref().map(|_| "offered".into()),
                    file,
                    progress: 0,
                    reply,
                    author: None,
                };
                let inserted = {
                    let mut store = state.store.lock().unwrap();
                    if let Some(contact) = state.peers.lock().unwrap().get(&peer) {
                        store.connection.execute(
                            "INSERT OR IGNORE INTO contacts VALUES(?1,?2)",
                            params![peer, serde_json::to_string(&contact.contact)?],
                        )?;
                    }
                    let inserted = store.insert(&message)?;
                    if inserted
                        && message
                            .file
                            .as_ref()
                            .is_some_and(|file| file.size <= 10 * 1024 * 1024)
                        && store.settings()?.auto_receive
                    {
                        // A missing destination leaves the offer available for manual acceptance.
                        let _ = store.decide(&peer, false, id, "accepted");
                        state.wake(&peer);
                    }
                    inserted
                };
                if inserted {
                    state.typing.lock().unwrap().remove(&peer);
                }
                channel.send(&Packet::Ack)?;
                if let Some(app) = app.filter(|_| inserted) {
                    let _ = app.emit("lanword-change", &peer);
                    let _ = notify(
                        app,
                        state,
                        &peer,
                        None,
                        message.file.is_some(),
                        &message.text,
                    );
                }
            }
            Packet::RoomInvite(room) => {
                if room.revision != 0 || !room.visible(&state.id, None) {
                    return Err("invalid room invitation".into());
                }
                let inserted = rooms::accept_update(state, &peer, &room)?;
                channel.send(&Packet::Ack)?;
                if let Some(app) = app.filter(|_| inserted) {
                    let _ = app.emit("lanword-change", ());
                }
            }
            Packet::RoomUpdate(room) => {
                let updated = rooms::accept_update(state, &peer, &room)?;
                if let Some(app) = app.filter(|_| updated) {
                    let _ = app.emit("lanword-change", ());
                }
                channel.send(&Packet::Ack)?;
            }
            Packet::RoomLeave { room, joined } => {
                let updated = rooms::accept_leave(state, &room, &peer, joined)?;
                if updated {
                    state.wake_all();
                }
                if let Some(app) = app.filter(|_| updated) {
                    let _ = app.emit("lanword-change", ());
                }
                channel.send(&Packet::Ack)?;
            }
            Packet::Change(change) => {
                let chat = change.room.clone().unwrap_or_else(|| peer.clone());
                if crate::actions::incoming(state, &peer, &change)? {
                    if let Some(app) = app {
                        let _ = app.emit("lanword-change", &chat);
                    }
                }
                channel.send(&Packet::Ack)?;
            }
            Packet::Shared {
                reply,
                file,
                room,
                id,
                text,
                author,
                revision,
            } => {
                let received = rooms::receive(
                    state,
                    &peer,
                    &room,
                    id,
                    &author,
                    &text,
                    revision,
                    file.as_ref(),
                    reply,
                )?;
                if let Some(app) = app.filter(|_| matches!(received, rooms::Received::Inserted)) {
                    let _ = app.emit("lanword-change", &room);
                    let _ = notify(app, state, &room, Some(&author), file.is_some(), &text);
                }
                channel.send(&match received {
                    rooms::Received::WaitingForInvite => Packet::RoomUnavailable,
                    rooms::Received::RoomClosed => Packet::RoomClosed,
                    _ => Packet::Ack,
                })?;
            }
            Packet::Read(id) => {
                crate::actions::receipt(state, &peer, id, true)?;
                let changed = state.store.lock().unwrap().connection.execute(
                    "UPDATE messages SET delivery='read' WHERE peer=?1 AND id=?2 AND outgoing=1",
                    params![peer, id],
                )?;
                if let Some(app) = app.filter(|_| changed > 0) {
                    let _ = app.emit("lanword-change", &peer);
                }
                channel.send(&Packet::Ack)?;
            }
            Packet::Decision {
                id,
                outgoing,
                status,
            } => {
                let prior = match (outgoing, status.as_str()) {
                    (true, "accepted" | "rejected") => "transfer='offered'",
                    (true, "complete") => "transfer IN ('offered','accepted')",
                    (_, "cancelled") => "transfer IN ('offered','accepted')",
                    _ => return Err("invalid decision".into()),
                };
                let changed = state.store.lock().unwrap().connection.execute(
                    &format!("UPDATE messages SET transfer=?1 WHERE peer=?2 AND id=?3 AND outgoing=?4 AND {prior}"),
                    params![status, peer, id, outgoing],
                )?;
                if let Some(app) = app.filter(|_| changed > 0) {
                    state.transfer_changed(app, &peer, id, outgoing);
                }
                if changed == 1 && status == "complete" {
                    alerts::completed(state, &peer);
                }
                channel.send(&Packet::Ack)?;
            }
            Packet::Download { id, offset } => {
                return serve_file(app, state, &mut channel, id, offset);
            }
            _ => return Err("unexpected packet".into()),
        }
    }
    Ok(())
}

struct Rate {
    bytes: u64,
    at: Instant,
    speed: f64,
}

impl Rate {
    fn new(offset: u64) -> Self {
        Self {
            bytes: offset,
            at: Instant::now(),
            speed: 0.0,
        }
    }

    fn sample(&mut self, bytes: u64, now: Instant) -> u64 {
        let seconds = now.duration_since(self.at).as_secs_f64();
        let delta = bytes.saturating_sub(self.bytes);
        let speed = delta as f64 / seconds.max(0.001);
        self.speed = if self.speed == 0.0 || seconds > 2.0 || delta == 0 {
            speed
        } else {
            self.speed * 0.65 + speed * 0.35
        };
        self.bytes = bytes;
        self.at = now;
        self.speed.round() as u64
    }
}
fn serve_file(
    app: Option<&AppHandle>,
    state: &Lanword,
    channel: &mut Channel,
    id: uuid::Uuid,
    offset: u64,
) -> Result<()> {
    let peer = channel.peer.clone();
    let (path, size, chat) = {
        let store = state.store.lock().unwrap();
        let message = store
            .message(&peer, true, id)?
            .ok_or("file offer not found")?;
        if message.transfer.as_deref() != Some("accepted") {
            return Err("file offer not accepted".into());
        }
        (
            store.attachment_path(&peer, id, true)?,
            message.file.ok_or("file missing")?.size,
            store.connection.query_row(
                "SELECT coalesce(room,peer) FROM messages WHERE peer=?1 AND id=?2 AND outgoing=1",
                params![peer, id],
                |row| row.get::<_, String>(0),
            )?,
        )
    };
    if offset > size {
        return Err("invalid resume offset".into());
    }
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    channel.send(&Packet::Ack)?;
    let mut remaining = size - offset;
    let mut buffer = [0; transport::CHUNK];
    let mut rate = Rate::new(offset);
    while remaining > 0 {
        let length = remaining.min(buffer.len() as u64) as usize;
        file.read_exact(&mut buffer[..length])?;
        channel.write(&buffer[..length])?;
        remaining -= length as u64;
        if rate.at.elapsed() >= Duration::from_millis(300) || remaining == 0 {
            if !state.available() {
                return Err("transfer paused".into());
            }
            let store = state.store.lock().unwrap();
            if store.connection.execute(
                "UPDATE messages SET progress=?1 WHERE peer=?2 AND id=?3 AND outgoing=1 AND transfer='accepted'",
                params![size - remaining, peer, id],
            )? == 0 || state.stopping.load(Ordering::Relaxed) {
                return Err("transfer cancelled".into());
            }
            drop(store);
            let speed = rate.sample(size - remaining, Instant::now());
            if let Some(app) = app {
                let _ = app.emit(
                    "lanword-speed",
                    (&chat, id, true, &peer, size - remaining, speed),
                );
            }
        }
    }
    Ok(())
}

fn download(app: &AppHandle, state: &Lanword, peer: &Peer, message: Message) -> Result<()> {
    let size = message.file.as_ref().ok_or("file missing")?.size;
    let (partial, completed) = {
        let store = state.store.lock().unwrap();
        if let Some(incoming) = store.incoming_file(&message.peer, message.id)? {
            let directory = files::local_directory(&incoming.directory, false)?;
            let partial = directory.join(format!(".lanword-{}-{}.part", message.peer, message.id));
            let completed = incoming.name.map(|name| directory.join(name));
            (partial, completed)
        } else {
            let path = store.file(&message.peer, message.id, false);
            (path.with_extension("part"), Some(path))
        }
    };
    let published = !partial.try_exists()? && completed.is_some_and(|path| path.is_file());
    if !published {
        let mut writer = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&partial)?;
        let length = writer.metadata()?.len();
        let mut received = length.min(message.progress).min(size);
        if received != length {
            writer.set_len(received)?;
        }
        writer.seek(SeekFrom::Start(received))?;
        let mut channel = connect(state, peer)?;
        channel.send(&Packet::Download {
            id: message.id,
            offset: received,
        })?;
        channel.ack()?;
        let mut rate = Rate::new(received);
        let chat: String = state.store.lock().unwrap().connection.query_row(
            "SELECT coalesce(room,peer) FROM messages WHERE peer=?1 AND id=?2 AND outgoing=0",
            params![message.peer, message.id],
            |row| row.get(0),
        )?;
        while received < size {
            let data = channel.read()?;
            if data.is_empty() || data.len() as u64 > size - received {
                return Err("invalid file length".into());
            }
            writer.write_all(data)?;
            received += data.len() as u64;
            if rate.at.elapsed() >= Duration::from_millis(300) || received == size {
                writer.sync_data()?;
                if state.store.lock().unwrap().connection.execute(
                    "UPDATE messages SET progress=?1 WHERE peer=?2 AND id=?3 AND outgoing=0 AND transfer='accepted'",
                    params![received, message.peer, message.id],
                )? == 0 || !state.available() {
                    return Err("transfer paused".into());
                }
                let speed = rate.sample(received, Instant::now());
                let _ = app.emit(
                    "lanword-speed",
                    (&chat, message.id, false, &message.peer, received, speed),
                );
            }
        }
        writer.sync_all()?;
        drop(writer);
    }
    state
        .store
        .lock()
        .unwrap()
        .finish_download(&message, &partial)
}

fn exchange(
    app: &AppHandle,
    state: &Lanword,
    peer: &Peer,
    refresh: bool,
    cached: &mut Option<Channel>,
) -> Result<()> {
    let id = &peer.contact.id;
    let (pending, controls) = {
        let store = state.store.lock().unwrap();
        (
            store.pending(id)?,
            store.controls(id, peer.managed_rooms, peer.actions)?,
        )
    };
    // Typing hints are transient. Never persist or retry them with the message queue.
    let typing = state
        .peers
        .lock()
        .unwrap()
        .get_mut(id)
        .and_then(|peer| peer.pending_typing.take())
        .filter(|(at, _)| at.elapsed() < Duration::from_secs(2));
    if pending.is_empty() && controls.is_empty() && !refresh && typing.is_none() {
        return Ok(());
    }
    let active = !pending.is_empty() || !controls.is_empty() || typing.is_some();
    let another = !pending.is_empty() || controls.len() == 30;
    let mut channel = match cached.take() {
        Some(c) => c,
        None => connect(state, peer)?,
    };
    let public = controls
        .iter()
        .take_while(|(_, packet)| {
            matches!(
                packet, Packet::Shared { room, .. } if room == rooms::PUBLIC
            )
        })
        .count();
    for (seq, packet) in &controls[..public] {
        send_control(state, &mut channel, *seq, packet)?;
    }
    if refresh {
        channel.send(&Packet::Contact(state.profile(true)?.0))?;
        channel.ack()?;
        channel.send(&Packet::Profile)?;
        if let Packet::Contact(contact) = channel.packet()? {
            if contact.id == *id && valid_contact(&contact) {
                state.store.lock().unwrap().contact(&contact)?;
                let _ = app.emit("lanword-change", "directory");
            }
        }
    }
    for message in pending {
        channel.send(&Packet::Message {
            id: message.id,
            text: message.text,
            file: message.file,
            reply: message.reply,
        })?;
        channel.ack()?;
        crate::actions::receipt(state, id, message.id, false)?;
        state.store.lock().unwrap().connection.execute(
            "UPDATE messages SET delivery='delivered', text=CASE WHEN EXISTS(
              SELECT 1 FROM extras WHERE chat=?1 AND id=?2 AND outgoing=1 AND hidden=1
            ) THEN '' ELSE text END WHERE peer=?1 AND id=?2 AND outgoing=1 AND delivery='queued'",
            params![id, message.id],
        )?;
        let _ = app.emit("lanword-change", id);
    }
    for (seq, packet) in &controls[public..] {
        send_control(state, &mut channel, *seq, packet)?;
    }
    if let Some((at, active)) = typing
        && at.elapsed() < Duration::from_secs(2)
    {
        channel.send(&Packet::Typing(active))?;
        channel.ack()?;
    }
    if another {
        peer.wake.notify_one();
    }
    if active {
        *cached = Some(channel);
    }
    Ok(())
}

fn send_control(state: &Lanword, channel: &mut Channel, seq: i64, packet: &Packet) -> Result<()> {
    channel.send(packet)?;
    let response = channel.packet()?;
    let mut store = state.store.lock().unwrap();
    let transaction = store.connection.transaction()?;
    let removed = transaction.execute("DELETE FROM outbox WHERE seq=?1", [seq])?;
    match response {
        Packet::Ack => {
            if let Packet::Shared { id, .. } = packet {
                transaction.execute(
                    "UPDATE audience SET delivered=coalesce(delivered,?3) WHERE id=?1 AND peer=?2",
                    params![id, channel.peer, now()],
                )?;
            }
        }
        Packet::RoomClosed if matches!(packet, Packet::Shared { .. }) => {
            if let Packet::Shared {
                room,
                id,
                file: Some(_),
                ..
            } = packet
            {
                transaction.execute("UPDATE messages SET transfer='cancelled' WHERE room=?1 AND peer=?2 AND id=?3 AND outgoing=1 AND transfer='offered'",params![room,channel.peer,id])?;
            }
        }
        Packet::RoomUnavailable if matches!(packet, Packet::Shared { .. }) => {
            if removed != 0 {
                Store::queue(&transaction, &channel.peer, packet)?;
            }
            transaction.commit()?;
            return Err("waiting for room invitation".into());
        }
        _ => return Err("invalid acknowledgment".into()),
    }
    transaction.commit()?;
    if matches!(packet, Packet::Decision { status,.. } if status=="accepted") {
        state.downloads.notify_one();
    }
    Ok(())
}

pub fn start(app: AppHandle, state: Arc<Lanword>) -> Result<()> {
    let socket = UdpSocket::bind(state.local_test.map_or(
        (Ipv4Addr::UNSPECIFIED, state.network.udp).into(),
        LocalTest::udp,
    ))?;
    let listener = TcpListener::bind(state.local_test.map_or(
        (Ipv4Addr::UNSPECIFIED, state.network.tcp).into(),
        LocalTest::tcp,
    ))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let discovery = state.clone();
    let events = app.clone();
    thread::spawn(move || {
        if let Err(error) = discover(events.clone(), &discovery, socket, port) {
            *discovery.network_error.lock().unwrap() = Some(error.to_string());
            let _ = events.emit("lanword-change", ());
        }
    });
    tauri::async_runtime::spawn(workers::listen(app.clone(), state.clone(), listener));
    tauri::async_runtime::spawn(workers::downloads(app, state));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use uuid::Uuid;

    #[test]
    fn throughput_excludes_resumed_data_and_resets_after_stalls() {
        let mut rate = Rate::new(900000);
        assert_eq!(
            rate.sample(950000, rate.at + Duration::from_millis(500)),
            100000
        );
        assert_eq!(rate.sample(960000, rate.at + Duration::from_secs(5)), 2000);
        assert_eq!(rate.sample(960000, rate.at + Duration::from_secs(1)), 0);
    }

    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!("lanword-test-{}", Uuid::new_v4())))
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn node(path: &Scratch, name: &str) -> Arc<Lanword> {
        let store = Store::open(path.0.clone()).unwrap();
        let settings = Settings {
            name: name.into(),
            ..Settings::default()
        };
        store
            .put("settings", &serde_json::to_vec(&settings).unwrap())
            .unwrap();
        Arc::new(Lanword::new(store, None).unwrap())
    }

    fn local_channel(from: &Lanword, to: &Arc<Lanword>, expected: Option<&str>) -> Result<Channel> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let endpoint = listener.local_addr()?;
        let to = to.clone();
        let actual = to.id.clone();
        thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                let _ = handle(None, &to, stream);
            }
        });
        Channel::connect(
            TcpStream::connect(endpoint)?,
            &from.private,
            Some(expected.unwrap_or(&actual)),
        )
    }

    #[test]
    fn typing_before_first_beacon_is_transient() {
        let a = Scratch::new();
        let b = Scratch::new();
        let alice = node(&a, "Alice");
        let bob = node(&b, "Bob");
        let mut channel = local_channel(&alice, &bob, None).unwrap();
        for active in [true, false, true] {
            channel.send(&Packet::Typing(active)).unwrap();
            channel.ack().unwrap();
            assert_eq!(bob.typing.lock().unwrap().contains_key(&alice.id), active);
        }
        assert!(
            bob.store
                .lock()
                .unwrap()
                .timeline(&alice.id, 60)
                .unwrap()
                .is_empty()
        );
        channel
            .send(&Packet::Message {
                id: Uuid::new_v4(),
                text: "Hello".into(),
                file: None,
                reply: None,
            })
            .unwrap();
        channel.ack().unwrap();
        assert!(bob.typing.lock().unwrap().is_empty());
    }

    #[test]
    fn history_cleanup_preserves_pending_messages_and_downloads() {
        let path = Scratch::new();
        let mut store = Store::open(path.0.clone()).unwrap();
        let download = path.0.join("report.txt");
        fs::write(&download, "saved").unwrap();
        store
            .connection
            .execute_batch(
                "
            INSERT INTO messages(id,peer,outgoing,text,time,delivery,file,transfer) VALUES
            (randomblob(16),'peer',1,'pending',1,'queued',NULL,NULL),
            (randomblob(16),'peer',0,'new',2,'delivered',NULL,NULL),
            (randomblob(16),'peer',1,'sent',3,'delivered',NULL,NULL),
            (randomblob(16),'peer',0,'',4,'read','{}','complete'),
            (randomblob(16),'peer',0,'',5,'read','{}','accepted');
            INSERT INTO shared_messages VALUES
            ('public',randomblob(16),0,'peer','seen',1,1),
            ('public',randomblob(16),0,'peer','new',2,0);
        ",
            )
            .unwrap();
        store.connection.execute("INSERT INTO received_files SELECT peer,id,?1,'report.txt' FROM messages WHERE transfer='complete'",[path.0.to_str().unwrap()]).unwrap();
        assert_eq!(store.clear_history(false).unwrap(), 2);
        assert_eq!(store.clear_history(true).unwrap(), 1);
        assert_eq!(store.clear_history(true).unwrap(), 0);
        drop(store);
        let reopened = Store::open(path.0.clone()).unwrap();
        let remaining: (usize,usize,usize) = reopened.connection.query_row(
            "SELECT (SELECT count(*) FROM messages),(SELECT count(*) FROM shared_messages),(SELECT count(*) FROM received_files)",
            [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
        assert_eq!(remaining, (3, 1, 0));
        assert_eq!(fs::read_to_string(download).unwrap(), "saved");
    }
    #[test]
    fn room_waits_for_invitation_and_accepts_only_members() {
        let owner_path = Scratch::new();
        let member_path = Scratch::new();
        let other_path = Scratch::new();
        let owner = node(&owner_path, "Owner");
        let member = node(&member_path, "Member");
        let other = node(&other_path, "Other");
        let room_id = format!("room-{}-{}", owner.id, Uuid::new_v4());
        let mut members = vec![owner.id.clone(), member.id.clone()];
        members.sort_unstable();
        let room = rooms::Room {
            id: room_id.clone(),
            name: String::new(),
            members,
            revision: 0,
            closed: false,
            joined: Default::default(),
        };
        let id = Uuid::new_v4();
        let message = Packet::Shared {
            reply: None,
            file: None,
            room: room_id.clone(),
            id,
            text: "Room message".into(),
            author: "Owner".into(),
            revision: 0,
        };

        let mut channel = local_channel(&owner, &member, None).unwrap();
        channel.send(&message).unwrap();
        assert!(matches!(channel.packet().unwrap(), Packet::RoomUnavailable));
        channel.send(&Packet::RoomInvite(room)).unwrap();
        channel.ack().unwrap();
        for _ in 0..2 {
            channel.send(&message).unwrap();
            channel.ack().unwrap();
        }

        let mut outside = local_channel(&other, &member, None).unwrap();
        outside
            .send(&Packet::Shared {
                reply: None,
                file: None,
                room: room_id.clone(),
                id: Uuid::new_v4(),
                text: "Other message".into(),
                author: "Other".into(),
                revision: 0,
            })
            .unwrap();
        assert!(matches!(outside.packet().unwrap(), Packet::RoomClosed));
        drop(channel);

        let mut store = member.store.lock().unwrap();
        let timeline = store.timeline(&room_id, 60).unwrap();
        assert_eq!(timeline.len(), 1);
        assert_eq!(timeline[0].author.as_deref(), Some("Owner"));
        assert_eq!(timeline[0].delivery, "delivered");
        store.mark_read(&room_id, &[id]).unwrap();
        assert_eq!(store.timeline(&room_id, 60).unwrap()[0].delivery, "read");
        assert!(matches!(
            store.controls(&owner.id, true, true).unwrap()[0].1,
            Packet::Change(_)
        ));
    }

    #[test]
    fn public_offer_is_private_until_accepted_and_waits_for_ack() {
        let a = Scratch::new();
        let b = Scratch::new();
        let sender = node(&a, "Sender");
        let receiver = node(&b, "Receiver");
        let id = Uuid::new_v4();
        let mut channel = local_channel(&sender, &receiver, None).unwrap();
        let offer = Packet::Shared {
            reply: None,
            file: Some(Attachment {
                name: "test.txt".into(),
                size: 10,
                mime: "text/plain".into(),
            }),
            room: rooms::PUBLIC.into(),
            id,
            text: "test.txt".into(),
            author: "Sender".into(),
            revision: 0,
        };
        for _ in 0..2 {
            channel.send(&offer).unwrap();
            channel.ack().unwrap();
        }
        let mut store = receiver.store.lock().unwrap();
        let shared = store.timeline(rooms::PUBLIC, 60).unwrap();
        assert_eq!(shared.len(), 1);
        assert_eq!(shared[0].transfer.as_deref(), Some("offered"));
        assert!(store.timeline(&sender.id, 60).unwrap().is_empty());
        store.decide(&sender.id, false, id, "accepted").unwrap();
        assert!(store.downloads().unwrap().is_empty());
        store.connection.execute("DELETE FROM outbox", []).unwrap();
        assert_eq!(store.downloads().unwrap().len(), 1);
    }

    #[test]
    fn lost_ack_and_restart_keep_one_copy_and_a_durable_queue() {
        let a = Scratch::new();
        let b = Scratch::new();
        let sender = node(&a, "A");
        let receiver = node(&b, "B");
        let id = Uuid::new_v4();
        let packet = Packet::Message {
            id,
            text: "once".into(),
            file: None,
            reply: None,
        };
        sender
            .store
            .lock()
            .unwrap()
            .insert(&Message {
                id,
                peer: receiver.id.clone(),
                outgoing: true,
                text: "once".into(),
                time: now(),
                delivery: "queued".into(),
                file: None,
                transfer: None,
                progress: 0,
                reply: None,
                author: None,
            })
            .unwrap();
        let mut channel = local_channel(&sender, &receiver, None).unwrap();
        channel.send(&packet).unwrap();
        // Simulate failure after the remote commit but before the sender records delivery.
        channel.ack().unwrap();
        drop(channel);
        drop(sender);
        let sender = node(&a, "A");
        assert_eq!(
            sender.store.lock().unwrap().pending(&receiver.id).unwrap()[0].id,
            id
        );
        let mut channel = local_channel(&sender, &receiver, None).unwrap();
        channel.send(&packet).unwrap();
        channel.ack().unwrap();
        assert_eq!(
            receiver
                .store
                .lock()
                .unwrap()
                .timeline(&sender.id, 60)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn encrypted_delivery_read_receipt_and_backup_survive_reopen() {
        let alice_path = Scratch::new();
        let bob_path = Scratch::new();
        let backup_path = Scratch::new();
        let alice = node(&alice_path, "Alice");
        let bob = node(&bob_path, "بابک");
        assert!(local_channel(&alice, &bob, Some(&"00".repeat(32))).is_err());
        let message = Message {
            id: Uuid::new_v4(),
            peer: bob.id.clone(),
            outgoing: true,
            text: "سلام 🌱".into(),
            time: now(),
            delivery: "queued".into(),
            file: None,
            transfer: None,
            progress: 0,
            reply: None,
            author: None,
        };
        alice.store.lock().unwrap().insert(&message).unwrap();
        let mut channel = local_channel(&alice, &bob, None).unwrap();
        for _ in 0..2 {
            channel
                .send(&Packet::Message {
                    id: message.id,
                    text: message.text.clone(),
                    file: None,
                    reply: None,
                })
                .unwrap();
            channel.ack().unwrap();
        }
        drop(channel);
        let mut store = bob.store.lock().unwrap();
        assert_eq!(store.timeline(&alice.id, 60).unwrap().len(), 1);
        store.mark_read(&alice.id, &[message.id]).unwrap();
        store.backup(&backup_path.0).unwrap();
        drop(store);
        let saved = Store::open(backup_path.0.clone()).unwrap();
        let (seq, packet) = saved
            .controls(&alice.id, true, true)
            .unwrap()
            .pop()
            .unwrap();
        assert!(seq > 0);
        assert!(matches!(packet, Packet::Read(id) if id == message.id));
        let mut channel = local_channel(&bob, &alice, None).unwrap();
        channel.send(&packet).unwrap();
        channel.ack().unwrap();
        let reopened = Store::open(alice_path.0.clone()).unwrap();
        let stored = reopened
            .message(&bob.id, true, message.id)
            .unwrap()
            .unwrap();
        assert_eq!(stored.text, "سلام 🌱");
        assert_eq!(stored.delivery, "read");
    }

    #[test]
    fn received_file_keeps_accepted_folder_without_replacing_files() {
        let destination = Scratch::new();
        let later_destination = Scratch::new();
        let user_data = Scratch::new();
        let backup_path = Scratch::new();
        fs::create_dir(&destination.0).unwrap();
        fs::write(destination.0.join("report.txt"), b"existing").unwrap();
        let mut store = Store::open(user_data.0.clone()).unwrap();
        let mut settings = Settings {
            download_directory: Some(destination.0.clone()),
            ..Settings::default()
        };
        store
            .put("settings", &serde_json::to_vec(&settings).unwrap())
            .unwrap();
        let message = Message {
            id: Uuid::new_v4(),
            peer: "ab".repeat(32),
            outgoing: false,
            text: String::new(),
            time: now(),
            delivery: "delivered".into(),
            file: Some(Attachment {
                name: "report.txt".into(),
                mime: "text/plain".into(),
                size: 3,
            }),
            transfer: Some("offered".into()),
            progress: 0,
            reply: None,
            author: None,
        };
        store.insert(&message).unwrap();
        store
            .decide(&message.peer, false, message.id, "accepted")
            .unwrap();
        settings.download_directory = Some(later_destination.0.clone());
        store
            .put("settings", &serde_json::to_vec(&settings).unwrap())
            .unwrap();
        drop(store);

        let mut store = Store::open(user_data.0.clone()).unwrap();
        let partial = destination.0.join("test.part");
        fs::write(&partial, b"new").unwrap();
        store.finish_download(&message, &partial).unwrap();
        let saved = store
            .attachment_path(&message.peer, message.id, false)
            .unwrap();
        assert_eq!(
            saved,
            destination.0.join("report (2).txt").canonicalize().unwrap()
        );
        assert_eq!(fs::read(saved).unwrap(), b"new");
        assert_eq!(
            fs::read(destination.0.join("report.txt")).unwrap(),
            b"existing"
        );
        assert!(!later_destination.0.exists());

        store.backup(&backup_path.0).unwrap();
        let backup = Store::open(backup_path.0.clone()).unwrap();
        let restored = backup
            .attachment_path(&message.peer, message.id, false)
            .unwrap();
        assert!(restored.starts_with(&backup_path.0));
        assert_eq!(fs::read(restored).unwrap(), b"new");
    }

    #[test]
    fn file_requires_acceptance_and_streams_from_resume_offset() {
        let alice_path = Scratch::new();
        let bob_path = Scratch::new();
        let alice = node(&alice_path, "Alice");
        let bob = node(&bob_path, "Bob");
        let id = Uuid::new_v4();
        let data = vec![47; transport::CHUNK * 2 + 500];
        let file = Attachment {
            name: "test.bin".into(),
            mime: "application/octet-stream".into(),
            size: data.len() as u64,
        };
        let store = alice.store.lock().unwrap();
        fs::write(store.file(&bob.id, id, true), &data).unwrap();
        store
            .insert(&Message {
                id,
                peer: bob.id.clone(),
                outgoing: true,
                text: String::new(),
                time: now(),
                delivery: "delivered".into(),
                file: Some(file.clone()),
                transfer: Some("offered".into()),
                progress: 0,
                reply: None,
                author: None,
            })
            .unwrap();
        drop(store);
        let mut refused = local_channel(&bob, &alice, None).unwrap();
        refused.send(&Packet::Download { id, offset: 0 }).unwrap();
        assert!(refused.ack().is_err());
        let mut channel = local_channel(&bob, &alice, None).unwrap();
        channel
            .send(&Packet::Decision {
                id,
                outgoing: true,
                status: "accepted".into(),
            })
            .unwrap();
        channel.ack().unwrap();
        drop(channel);
        let mut resumed = local_channel(&bob, &alice, None).unwrap();
        let offset = 1234;
        resumed.send(&Packet::Download { id, offset }).unwrap();
        resumed.ack().unwrap();
        let mut received = Vec::new();
        while received.len() < data.len() - offset as usize {
            received.extend_from_slice(resumed.read().unwrap());
        }
        assert_eq!(received, data[offset as usize..]);
    }
}
