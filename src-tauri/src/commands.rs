use crate::{
    files::{local_directory, local_path, safe_file_name},
    model::*,
    network::Lanword,
    rooms,
    storage::Store,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::{
    fs::{self, File, OpenOptions},
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::DialogExt;
use uuid::Uuid;

type Reply<T> = std::result::Result<T, String>;
type AppState<'a> = State<'a, Arc<Lanword>>;

fn reply<T>(result: Result<T>) -> Reply<T> {
    result.map_err(|error| error.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    contact: Contact,
    presence: Presence,
    unread: u32,
    typing: bool,
    last: Option<String>,
    last_file: bool,
    time: Option<i64>,
    pinned: bool,
    muted: bool,
    available: bool,
    shared_chats: bool,
    managed_rooms: bool,
    room_members: Option<usize>,
    room_management: Option<RoomManagement>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RoomManagement {
    owner: bool,
    revision: u32,
    members: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    username: String,
    settings: Settings,
    active_network: NetworkSettings,
    history_directory: PathBuf,
    default_download_directory: PathBuf,
    conversations: Vec<Conversation>,
    network_error: Option<String>,
    local_test: bool,
    public_unread: u32,
}

fn load_snapshot(state: &Lanword, only: Option<&str>) -> Result<Snapshot> {
    let active = state.reachable_peers();
    let typing = {
        let mut indicators = state.typing.lock().unwrap();
        indicators.retain(|_, time| time.elapsed() < std::time::Duration::from_secs(5));
        indicators.clone()
    };
    let store = state.store.lock().unwrap();
    let mut contacts: std::collections::BTreeMap<_, _> = store
        .contacts(only)?
        .into_iter()
        .map(|contact| (contact.id.clone(), contact))
        .collect();
    for (id, peer) in &active {
        if only.is_some_and(|key| key != id) {
            continue;
        }
        contacts
            .entry(id.clone())
            .or_insert_with(|| peer.contact.clone());
    }
    let mut conversations = Vec::new();
    for (id, contact) in contacts {
        let (last, last_file, time) = store.connection.query_row(
            "SELECT text,file IS NOT NULL,time FROM direct_visible WHERE peer=?1 ORDER BY time DESC,seq DESC LIMIT 1",
            [&id], |r| Ok((Some(r.get(0)?), r.get(1)?, Some(r.get(2)?))),
        ).optional()?.unwrap_or((None, false, None));
        let unread:u32 = store.connection.query_row(
            "SELECT count(*) FROM direct_visible WHERE peer=?1 AND outgoing=0 AND delivery='delivered'",
            [&id],
            |r| r.get(0),
        )?;
        let (pinned, muted) = store
            .connection
            .query_row(
                "SELECT pinned,muted FROM preferences WHERE peer=?1",
                [&id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .unwrap_or_default();
        conversations.push(Conversation {
            contact,
            presence: active.get(&id).map_or(Presence::Offline, |p| p.presence),
            unread: unread.max(u32::from(store.config(&format!("unread:{id}"))?.is_some())),
            typing: typing.contains_key(&id),
            last,
            last_file,
            time,
            pinned,
            muted,
            available: active.contains_key(&id),
            shared_chats: active.get(&id).is_some_and(|peer| peer.shared_chats),
            managed_rooms: active.get(&id).is_some_and(|peer| peer.managed_rooms),
            room_members: None,
            room_management: None,
        });
    }
    let mut statement = store.connection.prepare(
        "SELECT r.detail, m.text, COALESCE(m.time,r.created), COALESCE(p.pinned,0), COALESCE(p.muted,0),
                (SELECT count(*) FROM shared_visible WHERE room=r.id AND read=0)
         FROM rooms r
         LEFT JOIN shared_visible m ON m.seq=(
           SELECT seq FROM shared_visible WHERE room=r.id ORDER BY time DESC,seq DESC LIMIT 1
         )
         LEFT JOIN preferences p ON p.peer=r.id WHERE ?1 IS NULL OR r.id=?1",
    )?;
    let mut rows = statement.query([only])?;
    while let Some(row) = rows.next()? {
        let room: rooms::Room = serde_json::from_str(&row.get::<_, String>(0)?)?;
        if !room.visible(&state.id, rooms::departure(&store.connection, &room.id)?) {
            continue;
        }
        let owner = room.owner() == state.id;
        let member_count = room.members.len();
        conversations.push(Conversation {
            contact: Contact {
                personal: Personal::default(),
                id: room.id.clone(),
                name: room.name,
                username: String::new(),
                avatar: 0,
                photo: None,
            },
            presence: Presence::Offline,
            unread: row.get::<_, u32>(5)?.max(u32::from(
                store.config(&format!("unread:{}", room.id))?.is_some(),
            )),
            typing: false,
            last: row.get(1)?,
            last_file: false,
            time: row.get(2)?,
            pinned: row.get(3)?,
            muted: row.get(4)?,
            available: false,
            shared_chats: false,
            managed_rooms: false,
            room_members: Some(member_count),
            room_management: Some(RoomManagement {
                owner,
                revision: room.revision,
                members: room
                    .members
                    .into_iter()
                    .filter(|id| id != &state.id)
                    .collect(),
            }),
        });
    }
    Ok(Snapshot {
        username: state.username.clone(),
        active_network: state.network,
        history_directory: store.root.clone(),
        settings: store.settings()?,
        default_download_directory: store.default_download_directory.clone(),
        conversations,
        network_error: state.network_error.lock().unwrap().clone(),
        local_test: state.local_test.is_some(),
        public_unread: store.connection.query_row(
            "SELECT count(*) FROM shared_visible WHERE room=?1 AND read=0",
            [rooms::PUBLIC],
            |r| r.get(0),
        )?,
    })
}

#[tauri::command]
pub fn snapshot(state: AppState<'_>, only: Option<String>) -> Reply<Snapshot> {
    reply(load_snapshot(&state, only.as_deref()))
}

#[tauri::command]
pub fn timeline(state: AppState<'_>, peer: String, limit: u32) -> Reply<Vec<serde_json::Value>> {
    reply(crate::actions::timeline(&state, &peer, limit.max(60)))
}

#[tauri::command]
pub fn set_settings(app: AppHandle, state: AppState<'_>, mut settings: Settings) -> Reply<()> {
    if settings.network.udp < 1024
        || settings.network.tcp < 1024
        || !(250..=10000).contains(&settings.network.timeout_ms)
    {
        return Err("invalid network settings".into());
    }
    if let MessageSize::Pixels(size) = settings.message_size {
        settings.message_size = MessageSize::Pixels(size.clamp(12, 24));
    }
    settings.name = settings.name.trim().to_owned();
    settings.personal.first_name = settings.personal.first_name.trim().to_owned();
    settings.personal.last_name = settings.personal.last_name.trim().to_owned();
    settings.personal.about = settings.personal.about.trim().to_owned();
    if !settings.personal.valid()
        || settings.name.is_empty()
        || settings.name.chars().count() > 60
        || settings.name.len() > 240
        || settings.avatar >= 6
        || settings.photo.as_ref().is_some_and(|photo| {
            photo.len() > 32_000 || !photo.starts_with("data:image/jpeg;base64,")
        })
    {
        return Err("invalid profile".into());
    }
    let store = state.store.lock().unwrap();
    let old = reply(store.settings())?;
    if settings.download_directory != old.download_directory {
        if let Some(path) = settings.download_directory.as_ref() {
            settings.download_directory = Some(reply(local_directory(path, false))?);
        }
    }
    settings.presence = old.presence;
    if state.local_test.is_some() {
        settings.autostart = false;
    }
    if settings.hide_tray {
        settings.start_hidden = false;
        settings.minimize_to_tray = false;
        settings.tray_toggle = false;
    }
    let encoded = serde_json::to_vec(&settings).map_err(|e| e.to_string())?;
    if old.hide_tray != settings.hide_tray && state.local_test.is_none() {
        let tray = app.tray_by_id("lanword").ok_or("tray unavailable")?;
        if settings.hide_tray {
            crate::show(&app);
        }
        tray.set_visible(!settings.hide_tray)
            .map_err(|e| e.to_string())?;
    }
    let apply = (|| -> Reply<()> {
        if old.autostart != settings.autostart {
            let manager = app.autolaunch();
            let result = if settings.autostart {
                manager.enable()
            } else {
                manager.disable()
            };
            result.map_err(|e| e.to_string())?;
        }
        reply(store.put("settings", &encoded))
    })();
    if let Err(error) = apply {
        if old.autostart != settings.autostart {
            let manager = app.autolaunch();
            let _ = if old.autostart {
                manager.enable()
            } else {
                manager.disable()
            };
        }
        if old.hide_tray != settings.hide_tray
            && let Some(tray) = app.tray_by_id("lanword")
        {
            let _ = tray.set_visible(!old.hide_tray);
        }
        return Err(error);
    }
    drop(store);
    state.profile_changed();
    for window in app.webview_windows().values() {
        let _ = window.set_always_on_top(settings.always_on_top);
    }
    let _ = app.emit("lanword-change", ());
    Ok(())
}

#[tauri::command]
pub fn view_downloads(state: AppState<'_>, directory: Option<PathBuf>) -> Reply<()> {
    let default = state
        .store
        .lock()
        .unwrap()
        .default_download_directory
        .clone();
    let path = reply(local_directory(
        directory.as_deref().unwrap_or(&default),
        directory.is_none(),
    ))?;
    #[cfg(windows)]
    {
        let display = path.to_string_lossy();
        std::process::Command::new("explorer.exe")
            .arg(display.strip_prefix(r"\\?\").unwrap_or(&display))
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn choose_sound(app: AppHandle) -> Reply<Option<PathBuf>> {
    worker(move || {
        let Some(file) = app
            .dialog()
            .file()
            .add_filter("WAV", &["wav"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path()?;
        crate::alerts::play_custom(&path)?;
        Ok(Some(path))
    })
    .await
}

#[tauri::command]
pub async fn choose_download_directory(app: AppHandle) -> Reply<Option<PathBuf>> {
    worker(move || {
        let Some(path) = app.dialog().file().blocking_pick_folder() else {
            return Ok(None);
        };
        Ok(Some(local_directory(&path.into_path()?, false)?))
    })
    .await
}

pub fn presence(app: &AppHandle, state: &Lanword, value: Presence) -> Result<()> {
    let store = state.store.lock().unwrap();
    let mut settings = store.settings()?;
    settings.presence = value;
    store.put("settings", &serde_json::to_vec(&settings)?)?;
    drop(store);
    state.profile_changed();
    let _ = app.emit("lanword-change", ());
    Ok(())
}

#[tauri::command]
pub fn set_presence(app: AppHandle, state: AppState<'_>, value: Presence) -> Reply<()> {
    reply(presence(&app, &state, value))
}

fn known(state: &Lanword, peer: &str) -> Result<()> {
    if !valid_peer(peer) || peer == state.id {
        return Err("invalid peer".into());
    }
    let nearby = state
        .peers
        .lock()
        .unwrap()
        .get(peer)
        .map(|p| p.contact.clone());
    let store = state.store.lock().unwrap();
    let exists: bool = store.connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM contacts WHERE id=?1)",
        [peer],
        |r| r.get(0),
    )?;
    if !exists {
        store.contact(&nearby.ok_or("unknown peer")?)?;
    }
    Ok(())
}

#[tauri::command]
pub fn send_message(
    app: AppHandle,
    state: AppState<'_>,
    peer: String,
    text: String,
    reply_to: Option<Uuid>,
) -> Reply<()> {
    reply((|| {
        known(&state, &peer)?;
        let store = state.store.lock().unwrap();
        let text = text_message(&text, store.settings()?.preserve_spaces)?.to_owned();
        store.insert(&Message {
            id: Uuid::new_v4(),
            peer: peer.clone(),
            outgoing: true,
            text,
            time: now(),
            delivery: "queued".into(),
            file: None,
            transfer: None,
            progress: 0,
            reply: reply_to,
            author: None,
        })?;
        drop(store);
        state.wake(&peer);
        let _ = app.emit("lanword-change", &peer);
        Ok(())
    })())
}

#[tauri::command]
pub fn broadcast_message(
    app: AppHandle,
    state: AppState<'_>,
    text: String,
    recipients: Option<Vec<String>>,
) -> Reply<usize> {
    reply((|| {
        let mut available = state.reachable_peers();
        let recipients = match recipients {
            Some(mut ids) => {
                ids.sort_unstable();
                ids.dedup();
                ids.iter()
                    .map(|id| {
                        available
                            .remove(id)
                            .ok_or("one or more recipients are unavailable")
                    })
                    .collect::<std::result::Result<Vec<_>, _>>()?
            }
            None => available.into_values().collect(),
        };
        if recipients.is_empty() {
            return Err("no available recipients".into());
        }
        let mut store = state.store.lock().unwrap();
        let settings = store.settings()?;
        let text = text_message(&text, settings.preserve_spaces)?;
        if settings.name.is_empty() {
            return Err("profile unavailable".into());
        }
        let transaction = store.connection.transaction()?;
        let time = now();
        for peer in &recipients {
            let id = &peer.contact.id;
            transaction.execute(
                "INSERT OR IGNORE INTO contacts VALUES(?1,?2)",
                params![id, serde_json::to_string(&peer.contact)?],
            )?;
            Store::insert_message(
                &transaction,
                &Message {
                    id: Uuid::new_v4(),
                    peer: id.clone(),
                    outgoing: true,
                    text: text.to_owned(),
                    time,
                    delivery: "queued".into(),
                    file: None,
                    transfer: None,
                    progress: 0,
                    reply: None,
                    author: None,
                },
            )?;
        }
        transaction.commit()?;
        drop(store);
        for recipient in &recipients {
            state.wake(&recipient.contact.id);
        }
        let _ = app.emit("lanword-change", ());
        Ok(recipients.len())
    })())
}

#[tauri::command]
pub fn create_room(
    app: AppHandle,
    state: AppState<'_>,
    name: String,
    recipients: Vec<String>,
) -> Reply<String> {
    let id = reply(rooms::create(&state, name, recipients))?;
    state.wake_all();
    let _ = app.emit("lanword-change", ());
    Ok(id)
}

#[tauri::command]
pub fn send_shared(
    app: AppHandle,
    state: AppState<'_>,
    peer: String,
    text: String,
    reply_to: Option<Uuid>,
) -> Reply<()> {
    reply(rooms::send(
        &state,
        peer.clone(),
        &text,
        None,
        reply_to,
        None,
    ))?;
    let _ = app.emit("lanword-change", &peer);
    Ok(())
}

#[tauri::command]
pub fn edit_room(
    app: AppHandle,
    state: AppState<'_>,
    peer: String,
    revision: u32,
    name: String,
    recipients: Vec<String>,
) -> Reply<()> {
    reply(rooms::edit(&state, &peer, revision, name, recipients))?;
    state.wake_all();
    let _ = app.emit("lanword-change", ());
    Ok(())
}

#[tauri::command]
pub fn remove_room(app: AppHandle, state: AppState<'_>, peer: String, delete: bool) -> Reply<()> {
    reply(rooms::remove_or_leave(&state, &peer, delete))?;
    state.wake_all();
    let _ = app.emit("lanword-change", ());
    Ok(())
}

#[tauri::command]
pub fn read_messages(
    window: WebviewWindow,
    state: AppState<'_>,
    peer: String,
    ids: Vec<Uuid>,
) -> Reply<bool> {
    if !window.is_focused().unwrap_or(false) || ids.is_empty() {
        return Ok(false);
    }
    if state.active.lock().unwrap().get(window.label()) != Some(&peer) {
        return Ok(false);
    }
    reply(
        state
            .store
            .lock()
            .unwrap()
            .mark_read(&peer, &ids[..ids.len().min(3000)]),
    )?;
    if rooms::is_shared(&peer) {
        state.wake_all();
    } else {
        state.wake(&peer);
    }
    let _ = window.emit("lanword-change", &peer);
    Ok(true)
}

#[tauri::command]
pub fn active_chat(window: WebviewWindow, state: AppState<'_>, peer: Option<String>) {
    if let Some(id) = &peer {
        if state
            .store
            .lock()
            .unwrap()
            .connection
            .execute("DELETE FROM config WHERE key=?1", [format!("unread:{id}")])
            .unwrap_or(0)
            > 0
        {
            let _ = window.emit("lanword-change", id);
        }
    }
    let mut active = state.active.lock().unwrap();
    if let Some(peer) = peer {
        active.insert(window.label().into(), peer);
    } else {
        active.remove(window.label());
    }
}

#[tauri::command]
pub async fn open_settings(app: AppHandle, state: AppState<'_>) -> Reply<()> {
    reply((|| {
        if let Some(window) = app.get_webview_window("settings") {
            window.unminimize()?;
            window.set_focus()?;
            return Ok(());
        }
        let settings = state.store.lock().unwrap().settings()?;
        let theme = match settings.theme {
            Theme::Light => Some(tauri::Theme::Light),
            Theme::Dark => Some(tauri::Theme::Dark),
            Theme::System => None,
        };
        WebviewWindowBuilder::new(&app, "settings", WebviewUrl::App("index.html?settings".into()))
            .title("Lanword")
            .visible(false).focused(false).theme(theme)
            .inner_size(750., 603.).min_inner_size(470., 410.)
            .additional_browser_args("--disable-background-networking --disable-component-update --disable-sync --no-first-run")
            .build()?;
        Ok(())
    })())
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Reply<Option<(String, bool)>> {
    worker(move || {
        let Some(file) = app
            .dialog()
            .file()
            .add_filter("Lanword setup", &["exe"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path()?;
        if !local_path(&path) || !local_path(&path.canonicalize()?) {
            return Err("local installer required".into());
        }
        // Tauri NSIS bundles use Lanword_<version>_<architecture>-setup.exe.
        let version = path
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix("Lanword_"))
            .and_then(|s| s.strip_suffix("-setup.exe"))
            .and_then(|s| s.split_once('_'))
            .map(|(v, _)| v)
            .ok_or("invalid installer name")?;
        let parts = version
            .split('.')
            .map(str::parse::<u64>)
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let candidate: [u64; 3] = parts.try_into().map_err(|_| "invalid version")?;
        let current = &app.package_info().version;
        Ok(Some((
            version.to_owned(),
            candidate > [current.major, current.minor, current.patch],
        )))
    })
    .await
}

#[tauri::command]
pub async fn open_chat(app: AppHandle, state: AppState<'_>, peer: String) -> Reply<()> {
    reply((|| {
        known_conversation(&state, &peer)?;
        let settings = state.store.lock().unwrap().settings()?;
        let layout = settings.layout;
        if peer != rooms::PUBLIC && layout == Layout::Main {
            if let Some(window) = app.get_webview_window("main") {
                window.show()?;
                window.unminimize()?;
                window.set_focus()?;
                window.emit("lanword-open-chat", &peer)?;
            }
            return Ok(());
        }
        let label = if peer != rooms::PUBLIC && layout == Layout::Tabs {
            "chats".into()
        } else {
            format!("chat-{peer}")
        };
        if let Some(window) = app.get_webview_window(&label) {
            if window.is_visible()? || window.is_minimized()? {
                window.show()?;
                window.unminimize()?;
                window.set_focus()?;
            }
            window.emit("lanword-open-chat", &peer)?;
        } else {
            let theme = match settings.theme {
                Theme::Light => Some(tauri::Theme::Light),
                Theme::Dark => Some(tauri::Theme::Dark),
                Theme::System => None,
            };
            let initial_theme = theme.or_else(|| {
                app.get_webview_window("main")
                    .and_then(|window| window.theme().ok())
            });
            let background = match initial_theme {
                Some(tauri::Theme::Dark) => tauri::webview::Color(24, 28, 38, 255),
                _ => tauri::webview::Color(255, 255, 255, 255),
            };
            WebviewWindowBuilder::new(
                &app,
                &label,
                WebviewUrl::App(format!("index.html?peer={peer}").into()),
            )
            .title(if peer == rooms::PUBLIC {
                match settings.language {
                    Language::Fa => "گفت‌وگوی عمومی · Lanword",
                    Language::En => "Public chat · Lanword",
                }
            } else { "Lanword" })
            .visible(false)
            .focused(false)
            .theme(theme)
            .background_color(background)
            .inner_size(600., 610.)
            .min_inner_size(340., 400.)
            .additional_browser_args("--disable-background-networking --disable-component-update --disable-sync --no-first-run")
            .build()?;
        }
        Ok(())
    })())
}

pub(crate) fn known_conversation(state: &Lanword, peer: &str) -> Result<()> {
    if peer == rooms::PUBLIC {
        return Ok(());
    }
    if rooms::is_shared(peer) {
        rooms::active(&state.store.lock().unwrap().connection, peer, &state.id)?;
        return Ok(());
    }
    known(state, peer)
}

fn place_window(window: &WebviewWindow) -> tauri::Result<()> {
    let Some(main) = window.app_handle().get_webview_window("main") else {
        return Ok(());
    };
    let Some(monitor) = main.current_monitor()? else {
        return Ok(());
    };
    let area = monitor.work_area();
    let pos = main.outer_position()?;
    let parent = main.outer_size()?;
    let size = window.outer_size()?;
    let gap = (10.0 * monitor.scale_factor()).round() as i32;
    let left = area.position.x;
    let top = area.position.y;
    let max_x = left + (area.size.width.saturating_sub(size.width)) as i32;
    let max_y = top + (area.size.height.saturating_sub(size.height)) as i32;
    let right = pos.x + parent.width as i32 + gap;
    let before = pos.x - size.width as i32 - gap;
    let x = if right <= max_x {
        right
    } else if before >= left {
        before
    } else {
        pos.x + (parent.width as i32 - size.width as i32) / 2
    };
    window.set_position(tauri::PhysicalPosition::new(
        x.clamp(left, max_x),
        pos.y.clamp(top, max_y),
    ))
}

#[tauri::command]
pub fn show_ready_chat(window: WebviewWindow) -> Reply<()> {
    reply((|| {
        if matches!(window.label(), "settings" | "chats") || window.label().starts_with("chat-") {
            crate::desktop::restore(&window);
            let _ = place_window(&window);
            window.show()?;
            window.set_focus()?;
        }
        Ok(())
    })())
}

#[tauri::command]
pub fn close_chat_window(window: WebviewWindow) -> Reply<()> {
    if matches!(window.label(), "settings" | "chats") || window.label().starts_with("chat-room-") {
        window.close().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn preference(
    app: AppHandle,
    state: AppState<'_>,
    peer: String,
    pinned: bool,
    muted: bool,
    duration: Option<u32>,
) -> Reply<()> {
    reply((|| {
        known_conversation(&state, &peer)?;
        let until = match duration {
            Some(hours @ (1 | 24)) => now() + i64::from(hours) * 3600000,
            _ => i64::from(muted),
        };
        state.store.lock().unwrap().connection.execute(
            "INSERT INTO preferences VALUES(?1,?2,?3) ON CONFLICT(peer) DO UPDATE SET pinned=excluded.pinned,muted=CASE WHEN ?4 AND muted>1 AND excluded.muted=1 THEN muted ELSE excluded.muted END",
            params![peer, pinned, until,duration.is_none()],
        )?;
        let _ = app.emit("lanword-change", "directory");
        Ok(())
    })())
}

fn mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

async fn worker<T: Send + 'static>(task: impl FnOnce() -> Result<T> + Send + 'static) -> Reply<T> {
    tauri::async_runtime::spawn_blocking(move || reply(task()))
        .await
        .map_err(|error| error.to_string())?
}

struct ClipboardFile(PathBuf);
impl Drop for ClipboardFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[tauri::command]
pub async fn offer_file(
    app: AppHandle,
    state: AppState<'_>,
    peer: String,
    path: Option<PathBuf>,
    forwarded: Option<(String, Uuid, bool)>,
    image: Option<String>,
) -> Reply<()> {
    let state = state.inner().clone();
    worker(move || {
        known_conversation(&state, &peer)?;
        let mut override_name = None;
        let mut temporary = None;
        let source = if let Some((from, id, out)) = forwarded {
            let (source, info) = attachment(&state, &from, id, out)?;
            override_name = Some(safe_file_name(&info.name));
            source
        } else if let Some(data) = image {
            if data.len() > 24 * 1024 * 1024 {
                return Err("Image too large".into());
            }
            let bytes = STANDARD.decode(data)?;
            if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err("Invalid PNG".into());
            }
            let file = state
                .store
                .lock()
                .unwrap()
                .root
                .join(format!("Clipboard-{}.png", Uuid::new_v4()));
            temporary = Some(ClipboardFile(file.clone()));
            fs::write(&file, bytes)?;
            file
        } else {
            match path {
                Some(path) => path,
                None => {
                    let Some(path) = app.dialog().file().blocking_pick_file() else {
                        return Ok(());
                    };
                    path.into_path()?
                }
            }
        };
        let _cleanup = temporary;
        if !local_path(&source) || !local_path(&source.canonicalize()?) {
            return Err("select a local file".into());
        }
        let mut input = File::open(&source)?;
        let metadata = input.metadata()?;
        let size = metadata.len();
        if !metadata.is_file() || size > FILE_LIMIT {
            return Err("file must be 4 GiB or smaller".into());
        }
        let name = source
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("invalid file name")?
            .to_owned();
        let name = override_name.unwrap_or(name);
        if name.len() > 512 {
            return Err("file name is too long".into());
        }
        let id = Uuid::new_v4();
        let file = state.store.lock().unwrap().file(&peer, id, true);
        let partial = file.with_extension("part");
        let copied = (|| -> Result<()> {
            let mut output = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&partial)?;
            if std::io::copy(&mut input.by_ref().take(size + 1), &mut output)? != size {
                return Err("file size changed during copy".into());
            }
            output.sync_all()?;
            drop(output);
            fs::rename(&partial, &file)?;
            Ok(())
        })();
        if copied.is_err() {
            let _ = fs::remove_file(&partial);
        }
        copied?;
        let attachment = Attachment {
            mime: mime(Path::new(&name)).into(),
            name,
            size,
        };
        if rooms::is_shared(&peer) {
            let name = attachment.name.clone();
            let result = rooms::send(
                &state,
                peer.clone(),
                &name,
                Some((id, attachment)),
                None,
                None,
            );
            if result.is_err() {
                let _ = fs::remove_file(file);
            }
            if result.is_ok() {
                let _ = app.emit("lanword-change", &peer);
            }
            return result;
        }
        state.store.lock().unwrap().insert(&Message {
            id,
            peer: peer.clone(),
            outgoing: true,
            text: String::new(),
            time: now(),
            delivery: "queued".into(),
            file: Some(attachment),
            transfer: Some("offered".into()),
            progress: 0,
            reply: None,
            author: None,
        })?;
        state.wake(&peer);
        let _ = app.emit("lanword-change", &peer);
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn decide_file(
    app: AppHandle,
    state: AppState<'_>,
    peer: String,
    id: Uuid,
    outgoing: bool,
    decision: String,
) -> Reply<()> {
    if !matches!(decision.as_str(), "accepted" | "rejected" | "cancelled") {
        return Err("invalid decision".into());
    }
    reply(
        state
            .store
            .lock()
            .unwrap()
            .decide(&peer, outgoing, id, &decision),
    )?;
    state.wake(&peer);
    state.transfer_changed(&app, &peer, id, outgoing);
    Ok(())
}

fn attachment(
    state: &Lanword,
    peer: &str,
    id: Uuid,
    outgoing: bool,
) -> Result<(PathBuf, Attachment)> {
    let store = state.store.lock().unwrap();
    let message = store
        .message(peer, outgoing, id)?
        .ok_or("message not found")?;
    if !outgoing && message.transfer.as_deref() != Some("complete") {
        return Err("file is still incomplete".into());
    }
    Ok((
        store.attachment_path(peer, id, outgoing)?,
        message.file.ok_or("attachment not found")?,
    ))
}

#[derive(Serialize)]
pub struct ChatFile {
    id: Uuid,
    peer: String,
    outgoing: bool,
    time: i64,
    file: Attachment,
}

fn library(store: &Store, chat: &str) -> Result<Vec<ChatFile>> {
    // Shared sends have a local copy plus one transfer record per recipient.
    let sql = if rooms::is_shared(chat) {
        "SELECT s.id,m.peer,s.outgoing,s.time,m.file FROM shared_visible s JOIN messages m
         ON m.room=s.room AND m.id=s.id AND m.outgoing=s.outgoing
         WHERE s.room=?1 AND (s.outgoing=0 OR m.peer=s.room) AND m.transfer='complete'
         ORDER BY s.time DESC,s.seq DESC"
    } else {
        "SELECT id,peer,outgoing,time,file FROM direct_visible WHERE peer=?1 AND file IS NOT NULL
         AND (transfer='complete' OR (outgoing=1 AND transfer IN ('offered','accepted')))
         ORDER BY time DESC,seq DESC"
    };
    let mut statement = store.connection.prepare(sql)?;
    let mut rows = statement.query([chat])?;
    let mut files = Vec::new();
    while let Some(row) = rows.next()? {
        files.push(ChatFile {
            id: row.get(0)?,
            peer: row.get(1)?,
            outgoing: row.get(2)?,
            time: row.get(3)?,
            file: serde_json::from_str(&row.get::<_, String>(4)?)?,
        });
    }
    Ok(files)
}

#[tauri::command]
pub async fn chat_files(state: AppState<'_>, peer: String) -> Reply<Vec<ChatFile>> {
    let state = state.inner().clone();
    worker(move || library(&state.store.lock().unwrap(), &peer)).await
}

#[tauri::command]
pub async fn preview(
    state: AppState<'_>,
    peer: String,
    id: Uuid,
    outgoing: bool,
) -> Reply<Option<String>> {
    let state = state.inner().clone();
    worker(move || {
        let (path, file) = attachment(&state, &peer, id, outgoing)?;
        const MAX_PREVIEW: u64 = 16 * 1024 * 1024;
        if !file.mime.starts_with("image/") || file.size > MAX_PREVIEW {
            return Ok(None);
        }
        let mut data = Vec::new();
        File::open(path)?
            .take(MAX_PREVIEW + 1)
            .read_to_end(&mut data)?;
        if data.len() as u64 > MAX_PREVIEW {
            return Ok(None);
        }
        let kind = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            "png"
        } else if data.starts_with(b"\xff\xd8\xff") {
            "jpeg"
        } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
            "gif"
        } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
            "webp"
        } else {
            return Ok(None);
        };
        Ok(Some(format!(
            "data:image/{kind};base64,{}",
            STANDARD.encode(data)
        )))
    })
    .await
}

#[tauri::command]
pub async fn open_attachment(
    state: AppState<'_>,
    peer: String,
    id: Uuid,
    outgoing: bool,
) -> Reply<()> {
    let state = state.inner().clone();
    worker(move || {
        let (source, file) = attachment(&state, &peer, id, outgoing)?;
        let name = safe_file_name(&file.name);
        let extension = Path::new(&name)
            .extension()
            .and_then(|part| part.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !matches!(
            extension.as_str(),
            "txt"
                | "md"
                | "log"
                | "csv"
                | "pdf"
                | "doc"
                | "docx"
                | "xls"
                | "xlsx"
                | "ppt"
                | "pptx"
                | "odt"
                | "ods"
                | "odp"
                | "rtf"
                | "png"
                | "jpg"
                | "jpeg"
                | "webp"
                | "gif"
                | "bmp"
                | "tif"
                | "tiff"
                | "heic"
                | "mp3"
                | "wav"
                | "ogg"
                | "mp4"
                | "webm"
                | "mkv"
                | "mov"
                | "zip"
                | "7z"
                | "rar"
        ) {
            return Err("Use Show in folder for this file type.".into());
        }

        let source = source.canonicalize()?;
        if !local_path(&source) || !source.is_file() {
            return Err("local attachment not found".into());
        }
        let path = if source
            .extension()
            .and_then(|part| part.to_str())
            .is_some_and(|part| part.eq_ignore_ascii_case(&extension))
        {
            source
        } else {
            // Older attachments and sent copies are stored under a name without an extension.
            let prefix = if outgoing { "sent" } else { "received" };
            let folder = state
                .store
                .lock()
                .unwrap()
                .root
                .join("opened")
                .join(format!("{prefix}-{peer}-{id}"));
            let target = local_directory(&folder, true)?.join(name);
            if !target.is_file() {
                let staging = target.with_extension(format!("{}.part", Uuid::new_v4()));
                fs::copy(&source, &staging)?;
                if let Err(error) = crate::files::publish_file(&staging, &target) {
                    let _ = fs::remove_file(&staging);
                    if error.kind() != std::io::ErrorKind::AlreadyExists {
                        return Err(error.into());
                    }
                }
            }
            target.canonicalize()?
        };
        if !local_path(&path) {
            return Err("local attachment not found".into());
        }
        open_local_file(&path)
    })
    .await
}

#[cfg(windows)]
fn open_local_file(path: &Path) -> Result<()> {
    use std::{
        os::windows::ffi::OsStrExt,
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

    let path = path.to_string_lossy();
    let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
    let path: Vec<u16> = std::ffi::OsStr::new(path)
        .encode_wide()
        .chain([0])
        .collect();
    let verb: Vec<u16> = "open".encode_utf16().chain([0]).collect();
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        return Err("Windows could not open this file with its default app.".into());
    }
    Ok(())
}

#[cfg(not(windows))]
fn open_local_file(_path: &Path) -> Result<()> {
    Err("Opening files is available on Windows.".into())
}

#[tauri::command]
pub fn reveal_file(state: AppState<'_>, peer: String, id: Uuid, outgoing: bool) -> Reply<()> {
    reply((|| {
        let (path, _) = attachment(&state, &peer, id, outgoing)?;
        if !path.is_file() {
            return Err("local attachment not found".into());
        }
        let display = path.to_string_lossy();
        let display = display.strip_prefix(r"\\?\").unwrap_or(&display);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;

            std::process::Command::new("explorer.exe")
                .raw_arg(format!(r#"/select,"{display}""#))
                .spawn()?;
        }
        #[cfg(not(windows))]
        return Err("Showing files in a folder is available on Windows.".into());
        Ok(())
    })())
}

#[tauri::command]
pub fn clear_history(app: AppHandle, state: AppState<'_>, transfers: bool) -> Reply<usize> {
    let count = reply(state.store.lock().unwrap().clear_history(transfers))?;
    let _ = app.emit("lanword-change", ());
    Ok(count)
}

#[tauri::command]
pub async fn backup(app: AppHandle, state: AppState<'_>) -> Reply<bool> {
    let state = state.inner().clone();
    worker(move || {
        let Some(path) = app.dialog().file().blocking_pick_folder() else {
            return Ok(false);
        };
        let path = path.into_path()?;
        if !local_path(&path) {
            return Err("select a local destination".into());
        }
        let path = path.canonicalize()?;
        let store = state.store.lock().unwrap();
        if !local_path(&path) || path.starts_with(store.root.canonicalize()?) {
            return Err("select a local folder outside Lanword data".into());
        }
        let name = format!("Lanword-backup-{}", now());
        let staging = path.join(format!("{name}.partial"));
        store.backup(&staging)?;
        fs::rename(staging, path.join(name))?;
        Ok(true)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_excludes_hidden_unaccepted_and_other_chats() {
        let path = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let store = Store::open(path.clone()).unwrap();
        let db = &store.connection;
        let file = r#"{"name":"a.png","mime":"image/png","size":12}"#;
        for (chat, transfer) in [("A", "offered"), ("B", "complete"), ("A", "complete")] {
            db.execute(
                "INSERT INTO messages(id,peer,outgoing,text,time,delivery,file,transfer)
                VALUES(?1,?2,0,'',0,'read',?3,?4)",
                params![Uuid::new_v4(), chat, file, transfer],
            )
            .unwrap();
        }
        let items = library(&store, "A").unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].peer, "A");
        db.execute(
            "INSERT INTO extras(chat,id,outgoing,hidden) VALUES('A',?1,0,1)",
            [items[0].id],
        )
        .unwrap();
        assert!(library(&store, "A").unwrap().is_empty());
        assert_eq!(library(&store, "B").unwrap().len(), 1);
        drop(store);
        fs::remove_dir_all(path).unwrap();
    }
}
