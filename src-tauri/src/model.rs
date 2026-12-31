use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub const FILE_LIMIT: u64 = 4 * 1024 * 1024 * 1024;
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NetworkSettings {
    pub udp: u16,
    pub tcp: u16,
    pub timeout_ms: u32,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            udp: 47382,
            tcp: 47383,
            timeout_ms: 900,
        }
    }
}

pub const TEXT_LIMIT: usize = 16_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Presence {
    #[default]
    Online,
    Away,
    Busy,
    Offline,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub network: NetworkSettings,
    pub sounds: crate::alerts::Sounds,
    pub status_alerts: bool,
    pub notify_when_busy: bool,
    pub sound_when_busy: bool,
    pub auto_receive: bool,
    pub personal: Personal,
    pub hide_time: bool,
    pub show_date: bool,
    pub preserve_spaces: bool,
    pub message_size: MessageSize,
    pub ctrl_enter: bool,
    pub search_with_f: bool,
    pub emoji_with_period: bool,
    pub attach_with_o: bool,
    pub compact_list: bool,
    pub hide_previews: bool,
    pub reduce_motion: bool,
    pub always_on_top: bool,
    pub calendar: String,
    pub wallpaper: String,
    pub accent: Accent,
    pub name: String,
    pub avatar: u8,
    pub photo: Option<String>,
    pub presence: Presence,
    pub language: Language,
    pub theme: Theme,
    pub layout: Layout,
    pub autostart: bool,
    pub start_hidden: bool,
    pub hide_tray: bool,
    pub minimize_to_tray: bool,
    pub double_click_tray: bool,
    pub disable_notifications: bool,
    pub disable_message_banners: bool,
    pub tray_toggle: bool,
    pub private_notifications: bool,
    pub download_directory: Option<std::path::PathBuf>,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Fa,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Indigo,
    Teal,
    Violet,
    Blue,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    #[default]
    Tabs,
    Separate,
    Main,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Personal {
    pub first_name: String,
    pub last_name: String,
    pub about: String,
}

impl Personal {
    pub fn valid(&self) -> bool {
        self.first_name.chars().count() <= 40
            && self.last_name.chars().count() <= 40
            && self.about.chars().count() <= 160
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageSize {
    #[default]
    Auto,
    // Preserve the presets saved by older clients.
    Small,
    Normal,
    Large,
    #[serde(untagged)]
    Pixels(u8),
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Contact {
    #[serde(default)]
    pub personal: Personal,
    pub id: String,
    pub name: String,
    pub username: String,
    pub avatar: u8,
    pub photo: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub name: String,
    pub mime: String,
    pub size: u64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: Uuid,
    pub peer: String,
    pub outgoing: bool,
    pub text: String,
    pub time: i64,
    pub delivery: String,
    pub file: Option<Attachment>,
    pub transfer: Option<String>,
    pub progress: u64,
    pub reply: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub enum Packet {
    Message {
        id: Uuid,
        text: String,
        file: Option<Attachment>,
        reply: Option<Uuid>,
    },
    Typing(bool),
    Read(Uuid),
    Decision {
        id: Uuid,
        outgoing: bool,
        status: String,
    },
    Download {
        id: Uuid,
        offset: u64,
    },
    Profile,
    Contact(Contact),
    RoomInvite(crate::rooms::Room),
    RoomUpdate(crate::rooms::Room),
    RoomLeave {
        room: String,
        joined: u32,
    },
    Change(crate::actions::Change),
    Shared {
        #[serde(default)]
        reply: Option<Uuid>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<Attachment>,
        room: String,
        id: Uuid,
        text: String,
        author: String,
        #[serde(default)]
        revision: u32,
    },
    RoomUnavailable,
    RoomClosed,
    Ack,
}

pub fn text_message(text: &str, preserve_spaces: bool) -> Result<&str> {
    let text = if preserve_spaces { text } else { text.trim() };
    if text.trim().is_empty() || text.len() > TEXT_LIMIT || serde_json::to_vec(text)?.len() > 60_000
    {
        return Err("invalid message length".into());
    }
    Ok(text)
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub fn valid_peer(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
mod settings_tests {
    use super::*;

    #[test]
    fn chat_display_preferences_round_trip() {
        let defaults = Settings::default();
        assert!(matches!(defaults.message_size, MessageSize::Auto));
        assert!(!defaults.disable_message_banners);
        for size in ["small", "normal", "large", "auto"] {
            let legacy: Settings = serde_json::from_value(serde_json::json!({
                "messageSize": size, "disableNotifications": true
            }))
            .unwrap();
            assert!(!legacy.disable_message_banners);
            assert_eq!(serde_json::to_value(legacy).unwrap()["messageSize"], size);
        }
        let custom = Settings {
            message_size: MessageSize::Pixels(21),
            disable_message_banners: true,
            ..defaults
        };
        let saved = serde_json::to_vec(&custom).unwrap();
        let restored: Settings = serde_json::from_slice(&saved).unwrap();
        assert!(matches!(restored.message_size, MessageSize::Pixels(21)));
        assert!(restored.disable_message_banners);
        assert!(!restored.disable_notifications);
    }
}
