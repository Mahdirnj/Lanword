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

use crate::alerts::{self, Sound};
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
}

#[derive(Clone)]
pub struct Peer {
    pub contact: Contact,
    pub presence: Presence,
    pub address: SocketAddr,
    pub shared_chats: bool,
    pub managed_rooms: bool,
    seen: Instant,
    pending_typing: Option<(Instant, bool)>,
}

#[tauri::command]
pub fn set_typing(state: tauri::State<'_, Arc<Lanword>>, peer: String, typing: bool) {
    if let Some(target) = state.peers.lock().unwrap().get_mut(&peer) {
        target.pending_typing = Some((Instant::now(), typing));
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

    pub fn stop(&self) {
        self.stopping.store(true, Ordering::Relaxed);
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

fn discover(state: &Lanword, socket: UdpSocket, port: u16) -> Result<()> {
    socket.set_read_timeout(Some(Duration::from_millis(250)))?;
    let mut buffer = [0; 4096];
    let mut last = Instant::now() - Duration::from_secs(10);
    let mut previous = Vec::new();
    let mut links = if state.local_test.is_none() {
        interfaces()
    } else {
        Vec::new()
    };
    loop {
        let (contact, settings) = state.profile(false)?;
        let running = !state.stopping.load(Ordering::Relaxed);
        let presence = if !running {
            Presence::Offline
        } else {
            settings.presence
        };
        let visible = !contact.name.is_empty();
        let beacon = Beacon {
            protocol: VERSION.into(),
            contact,
            presence,
            port,
            running: Some(running),
            managed_rooms: true,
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
            previous = frame;
            last = Instant::now();
            state.peers.lock().unwrap().retain(|_, peer| {
                peer.seen.elapsed() < EXPIRY
                    && state.local_test.map_or_else(
                        || on_link(peer.address.ip(), &links),
                        |test| peer.address == test.peer().tcp(),
                    )
            });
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
                peers.remove(&beacon.contact.id);
            }
        } else {
            let mut contact = beacon.contact;
            contact.photo = None;
            let pending_typing = peers.get(&contact.id).and_then(|peer| peer.pending_typing);
            peers.insert(
                contact.id.clone(),
                Peer {
                    contact,
                    presence: beacon.presence,
                    address: SocketAddr::new(sender.ip(), beacon.port),
                    shared_chats: beacon.running == Some(true),
                    managed_rooms: beacon.managed_rooms,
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
    let focused = state.active.lock().unwrap().iter().any(|(label, id)| {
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
    if focused || !alerts::notifications(&settings) {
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
                    let _ = app.emit("lanword-change", ());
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
                    }
                    inserted
                };
                if inserted {
                    state.typing.lock().unwrap().remove(&peer);
                }
                channel.send(&Packet::Ack)?;
                if let Some(app) = app.filter(|_| inserted) {
                    let _ = app.emit("lanword-change", ());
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
                if let Some(app) = app.filter(|_| updated) {
                    let _ = app.emit("lanword-change", ());
                }
                channel.send(&Packet::Ack)?;
            }
            Packet::Shared {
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
                )?;
                if let Some(app) = app.filter(|_| matches!(received, rooms::Received::Inserted)) {
                    let _ = app.emit("lanword-change", ());
                    let _ = notify(app, state, &room, Some(&author), file.is_some(), &text);
                }
                channel.send(&match received {
                    rooms::Received::WaitingForInvite => Packet::RoomUnavailable,
                    rooms::Received::RoomClosed => Packet::RoomClosed,
                    _ => Packet::Ack,
                })?;
            }
            Packet::Read(id) => {
                state.store.lock().unwrap().connection.execute(
                    "UPDATE messages SET delivery='read' WHERE peer=?1 AND id=?2 AND outgoing=1",
                    params![peer, id],
                )?;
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
                if changed == 1 && status == "complete" {
                    alerts::completed(state, &peer);
                }
                channel.send(&Packet::Ack)?;
            }
            Packet::Download { id, offset } => return serve_file(state, &mut channel, id, offset),
            _ => return Err("unexpected packet".into()),
        }
    }
    Ok(())
}

fn serve_file(state: &Lanword, channel: &mut Channel, id: uuid::Uuid, offset: u64) -> Result<()> {
    let peer = channel.peer.clone();
    let (path, size) = {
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
    let mut progress = Instant::now();
    while remaining > 0 {
        let length = remaining.min(buffer.len() as u64) as usize;
        file.read_exact(&mut buffer[..length])?;
        channel.write(&buffer[..length])?;
        remaining -= length as u64;
        if progress.elapsed() >= Duration::from_millis(300) || remaining == 0 {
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
            progress = Instant::now();
        }
    }
    Ok(())
}

fn download(state: &Lanword, peer: &Peer, message: Message) -> Result<()> {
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
        let mut progress = Instant::now();
        while received < size {
            let data = channel.read()?;
            if data.is_empty() || data.len() as u64 > size - received {
                return Err("invalid file length".into());
            }
            writer.write_all(data)?;
            received += data.len() as u64;
            if progress.elapsed() >= Duration::from_millis(300) || received == size {
                writer.sync_data()?;
                if state.store.lock().unwrap().connection.execute(
                    "UPDATE messages SET progress=?1 WHERE peer=?2 AND id=?3 AND outgoing=0 AND transfer='accepted'",
                    params![received, message.peer, message.id],
                )? == 0 || !state.available() {
                    return Err("transfer paused".into());
                }
                progress = Instant::now();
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

fn exchange(state: &Lanword, peer: &Peer, refresh: bool) -> Result<()> {
    let id = &peer.contact.id;
    let (pending, controls) = {
        let store = state.store.lock().unwrap();
        (store.pending(id)?, store.controls(id, peer.managed_rooms)?)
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
    let mut channel = connect(state, peer)?;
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
    if refresh || !pending.is_empty() {
        channel.send(&Packet::Contact(state.profile(true)?.0))?;
        channel.ack()?;
        channel.send(&Packet::Profile)?;
        if let Packet::Contact(contact) = channel.packet()? {
            if contact.id == *id && valid_contact(&contact) {
                state.store.lock().unwrap().contact(&contact)?;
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
        state.store.lock().unwrap().connection.execute(
            "UPDATE messages SET delivery='delivered' WHERE peer=?1 AND id=?2 AND outgoing=1 AND delivery='queued'",
            params![id, message.id],
        )?;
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
    Ok(())
}

fn send_control(state: &Lanword, channel: &mut Channel, seq: i64, packet: &Packet) -> Result<()> {
    channel.send(packet)?;
    let response = channel.packet()?;
    let mut store = state.store.lock().unwrap();
    let transaction = store.connection.transaction()?;
    let removed = transaction.execute("DELETE FROM outbox WHERE seq=?1", [seq])?;
    match response {
        Packet::Ack => {}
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
        }
        _ => return Err("invalid acknowledgment".into()),
    }
    transaction.commit()?;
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
    thread::spawn(move || {
        if let Err(error) = discover(&discovery, socket, port) {
            *discovery.network_error.lock().unwrap() = Some(error.to_string());
        }
    });
    let status_app = app.clone();
    let incoming = state.clone();
    thread::spawn(move || {
        let open = Arc::new(AtomicUsize::new(0));
        while !incoming.stopping.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, address))
                    if open.load(Ordering::Relaxed) < 24
                        && incoming.available()
                        && incoming.local_test.map_or_else(
                            || on_link(address.ip(), &interfaces()),
                            |_| address.ip() == IpAddr::V4(Ipv4Addr::LOCALHOST),
                        ) =>
                {
                    open.fetch_add(1, Ordering::Relaxed);
                    let (incoming, app, open) = (incoming.clone(), app.clone(), open.clone());
                    thread::spawn(move || {
                        let result = handle(Some(&app), &incoming, stream);
                        if let Err(error) = result {
                            if incoming.local_test.is_some() {
                                eprintln!("Lanword local receiver: {error}");
                            }
                        }
                        open.fetch_sub(1, Ordering::Relaxed);
                    });
                }
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(90))
                }
                Err(error) => {
                    *incoming.network_error.lock().unwrap() = Some(error.to_string());
                    return;
                }
            }
        }
    });
    let sender = state.clone();
    thread::spawn(move || {
        let mut previous = HashMap::new();
        let started = Instant::now();
        let mut profiles = HashMap::<String, Instant>::new();
        while !sender.stopping.load(Ordering::Relaxed) {
            if sender.available() {
                let peers = sender.reachable_peers();
                if started.elapsed() > Duration::from_secs(4) {
                    alerts::presence_changes(&status_app, &sender, &previous, &peers);
                }
                previous = peers.clone();
                profiles.retain(|id, _| peers.contains_key(id));
                for (id, peer) in peers {
                    let refresh = profiles
                        .get(&id)
                        .is_none_or(|time| time.elapsed() >= Duration::from_secs(20));
                    match exchange(&sender, &peer, refresh) {
                        Ok(()) if refresh => {
                            profiles.insert(id, Instant::now());
                        }
                        Err(error) if sender.local_test.is_some() => {
                            eprintln!("Lanword local sender: {error}")
                        }
                        _ => {}
                    }
                }
            }
            thread::sleep(Duration::from_millis(700));
        }
    });
    thread::spawn(move || {
        while !state.stopping.load(Ordering::Relaxed) {
            if state.available() {
                let downloads = state.store.lock().unwrap().downloads();
                if let Ok(downloads) = downloads {
                    for message in downloads {
                        let peer = state.peers.lock().unwrap().get(&message.peer).cloned();
                        if let Some(peer) = peer {
                            if download(&state, &peer, message).is_ok() {
                                alerts::completed(&state, &peer.contact.id);
                            }
                        }
                    }
                }
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use uuid::Uuid;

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
        assert!(store.controls(&owner.id, true).unwrap().is_empty());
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
        let (seq, packet) = saved.controls(&alice.id, true).unwrap().pop().unwrap();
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
