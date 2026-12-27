use crate::{
    model::{Language, Presence, Settings},
    network::{Lanword, Peer},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use tauri_plugin_notification::NotificationExt;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Sound {
    IncomingMessage,
    PublicMessage,
    IncomingFile,
    TransferComplete,
    UserOnline,
    UserOffline,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Sounds {
    enabled: bool,
    events: Vec<Sound>,
    custom: HashMap<Sound, PathBuf>,
}

impl Default for Sounds {
    fn default() -> Self {
        Self {
            enabled: true,
            custom: HashMap::new(),
            events: vec![
                Sound::IncomingMessage,
                Sound::IncomingFile,
                Sound::TransferComplete,
            ],
        }
    }
}

#[tauri::command]
pub fn preview_sound(sound: Sound, path: Option<PathBuf>) -> Result<u32, String> {
    if let Some(path) = path {
        return play_custom(&path).map_err(|error| error.to_string());
    }
    play_default(sound)
}

pub fn play_custom(path: &Path) -> crate::model::Result<u32> {
    use crate::files::local_path;
    use std::io::Read;
    if !local_path(path)
        || !local_path(&path.canonicalize()?)
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
    {
        return Err("select a local WAV".into());
    }
    let mut file = std::fs::File::open(path)?;
    let mut header = [0; 36];
    file.read_exact(&mut header)?;
    let rate = u32::from_le_bytes(header[28..32].try_into()?);
    if &header[..4] != b"RIFF" || &header[8..16] != b"WAVEfmt " || rate == 0 {
        return Err("invalid WAV".into());
    }
    let duration =
        (file.metadata()?.len().saturating_sub(44) * 1000 / u64::from(rate)).clamp(100, 60000);
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Media::Audio::{
            PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT,
        };
        let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        if unsafe {
            PlaySoundW(
                name.as_ptr(),
                std::ptr::null_mut(),
                SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
            )
        } != 0
        {
            return Ok(duration as u32);
        }
    }
    Err("unsupported WAV".into())
}

fn play_default(sound: Sound) -> Result<u32, String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
        // PlaySound keeps the buffer after returning. Embedded assets have static lifetime.
        let wav: &'static [u8] = match sound {
            Sound::IncomingMessage => include_bytes!("../assets/sounds/incoming-message.wav"),
            Sound::PublicMessage => include_bytes!("../assets/sounds/public-message.wav"),
            Sound::IncomingFile => include_bytes!("../assets/sounds/incoming-file.wav"),
            Sound::TransferComplete => include_bytes!("../assets/sounds/transfer-complete.wav"),
            Sound::UserOnline => include_bytes!("../assets/sounds/user-online.wav"),
            Sound::UserOffline => include_bytes!("../assets/sounds/user-offline.wav"),
        };
        let flags = SND_MEMORY | SND_ASYNC | SND_NODEFAULT;
        if unsafe { PlaySoundW(wav.as_ptr().cast(), std::ptr::null_mut(), flags) } != 0 {
            return Ok(((wav.len() - 44) / 4 * 1000 / 44100) as u32);
        }
    }
    Err("Sound unavailable".into())
}

pub fn notifications(s: &Settings) -> bool {
    !s.disable_notifications && (s.presence != Presence::Busy || s.notify_when_busy)
}

pub fn play(s: &Settings, sound: Sound) {
    if s.sounds.enabled
        && s.sounds.events.contains(&sound)
        && (s.presence != Presence::Busy || s.sound_when_busy)
    {
        if let Some(path) = s.sounds.custom.get(&sound)
            && play_custom(path).is_ok()
        {
            return;
        }
        let _ = play_default(sound);
    }
}

pub fn muted(state: &Lanword, peer: &str) -> bool {
    state
        .store
        .lock()
        .unwrap()
        .connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM preferences WHERE peer=?1 AND (muted=1 OR muted>unixepoch()*1000))",
            [peer],
            |r| r.get(0),
        )
        .unwrap_or(true)
}

pub fn completed(state: &Lanword, peer: &str) {
    if !muted(state, peer) {
        if let Ok(settings) = state.store.lock().unwrap().settings() {
            play(&settings, Sound::TransferComplete);
        }
    }
}

pub fn presence_changes(
    app: &tauri::AppHandle,
    state: &Lanword,
    old: &HashMap<String, Peer>,
    new: &HashMap<String, Peer>,
) {
    for (from, to, online) in [(new, old, true), (old, new, false)] {
        for (id, peer) in from {
            if peer.presence == Presence::Offline
                || to.get(id).is_some_and(|p| p.presence != Presence::Offline)
            {
                continue;
            }
            let Ok(s) = state.store.lock().unwrap().settings() else {
                return;
            };
            if muted(state, id) {
                continue;
            }
            play(
                &s,
                if online {
                    Sound::UserOnline
                } else {
                    Sound::UserOffline
                },
            );
            if s.status_alerts && notifications(&s) {
                let status = match (s.language, online) {
                    (Language::En, true) => "online",
                    (Language::En, false) => "offline",
                    (Language::Fa, true) => "آنلاین",
                    (Language::Fa, false) => "آفلاین",
                };
                let _ = app
                    .notification()
                    .builder()
                    .title("Lanword")
                    .body(format!("{} · {status}", peer.contact.name))
                    .show();
            }
        }
    }
}
