use crate::model::{Layout, Result, Settings};
use crate::storage::Store;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use tauri::{PhysicalPosition, WebviewWindow};

#[derive(Clone, Copy)]
pub enum LocalTest {
    A,
    B,
}

impl LocalTest {
    pub fn from_args() -> Option<Self> {
        if !cfg!(debug_assertions) {
            return None;
        }
        match std::env::args_os().nth(1)?.to_str()? {
            "--local-test-a" => Some(Self::A),
            "--local-test-b" => Some(Self::B),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::A => "Test A",
            Self::B => "Test B",
        }
    }

    pub fn store(self, root: &Path) -> Result<Store> {
        let store = Store::open(root.join("local-test").join(self.label()))?;
        if store.config("settings")?.is_none() {
            let settings = Settings {
                name: self.label().into(),
                avatar: match self {
                    Self::A => 0,
                    Self::B => 2,
                },
                layout: Layout::Main,
                ..Settings::default()
            };
            store.put("settings", &serde_json::to_vec(&settings)?)?;
        }
        Ok(store)
    }

    pub fn udp(self) -> SocketAddr {
        let port = match self {
            Self::A => 47482,
            Self::B => 47484,
        };
        (Ipv4Addr::LOCALHOST, port).into()
    }

    pub fn tcp(self) -> SocketAddr {
        (Ipv4Addr::LOCALHOST, self.udp().port() + 1).into()
    }

    pub fn peer(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }

    pub fn configure_window(self, window: &WebviewWindow) -> tauri::Result<()> {
        window.set_title(&format!("Lanword · {}", self.label()))?;
        if let Some(monitor) = window.current_monitor()? {
            let area = monitor.work_area();
            let size = window.outer_size()?;
            let width = area.size.width as i32;
            let height = area.size.height as i32;
            let half = size.width as i32;
            let gap = if width >= half * 2 + 16 { 8 } else { 0 };
            let offset = match self {
                Self::A => width / 2 - half - gap,
                Self::B => width / 2 + gap,
            };
            window.set_position(PhysicalPosition::new(
                area.position.x + offset.clamp(0, (width - half).max(0)),
                area.position.y + ((height - size.height as i32) / 2).max(0),
            ))?;
        }
        Ok(())
    }
}
