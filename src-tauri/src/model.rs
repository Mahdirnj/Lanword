use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub const FILE_LIMIT: u64 = 4 * 1024 * 1024 * 1024;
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

#[derive(Clone, Serialize, Deserialize)]
pub struct Contact {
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
    Shared {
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

pub fn text_message(text: &str) -> Result<&str> {
    let text = text.trim();
    if text.is_empty() || text.len() > TEXT_LIMIT || serde_json::to_vec(text)?.len() > 60_000 {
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
