use crate::{commands, model::Result, network::Lanword, rooms};
use rusqlite::params;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

#[tauri::command]
pub fn chat_action(
    app: AppHandle,
    state: tauri::State<'_, Arc<Lanword>>,
    peer: String,
    delete: bool,
) -> std::result::Result<(), String> {
    let run = || -> Result<()> {
        commands::known_conversation(&state, &peer)?;
        let mut store = state.store.lock().unwrap();
        let shared = rooms::is_shared(&peer);
        if delete {
            let tx = store.connection.transaction()?;
            let source = if shared {
                "SELECT room,id,outgoing FROM shared_messages WHERE room=?1"
            } else {
                "SELECT peer,id,outgoing FROM messages WHERE peer=?1 AND room IS NULL"
            };
            tx.execute(&format!("INSERT INTO extras(chat,id,outgoing,hidden) SELECT *,1 FROM ({source}) WHERE true ON CONFLICT(chat,id,outgoing) DO UPDATE SET hidden=1,pinned=0"),[&peer])?;
            if shared {
                tx.execute(
                    "UPDATE shared_messages SET text='',read=1 WHERE room=?1",
                    [&peer],
                )?;
            } else {
                tx.execute("UPDATE messages SET text='' WHERE room IS NULL AND peer=?1 AND delivery!='queued'",[&peer])?;
            }
            tx.execute("UPDATE preferences SET pinned=0 WHERE peer=?1", [&peer])?;
            tx.execute(
                "DELETE FROM config WHERE key IN (?1,?2)",
                params![format!("draft:{peer}"), format!("unread:{peer}")],
            )?;
            tx.commit()?;
        } else {
            let ids = {
                let sql = if shared {
                    "SELECT id FROM shared_visible WHERE room=?1 AND outgoing=0 AND read=0"
                } else {
                    "SELECT id FROM direct_visible WHERE peer=?1 AND outgoing=0 AND delivery='delivered'"
                };
                let mut q = store.connection.prepare(sql)?;
                q.query_map([&peer], |r| r.get(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            };
            store.mark_read(&peer, &ids)?;
            store.connection.execute(
                "DELETE FROM config WHERE key=?1",
                [format!("unread:{peer}")],
            )?;
        }
        drop(store);
        if shared {
            state.wake_all();
        } else {
            state.wake(&peer);
        }
        if delete {
            let _ = app.emit("lanword-clear", &peer);
        }
        app.emit("lanword-change", peer)?;
        Ok(())
    };
    run().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn badge(window: WebviewWindow, pixels: Vec<u8>) -> std::result::Result<(), String> {
    if window.label() != "main" || (!pixels.is_empty() && pixels.len() != 4096) {
        return Err("Invalid badge".into());
    }
    #[cfg(windows)]
    window
        .set_overlay_icon(
            (!pixels.is_empty()).then(|| tauri::image::Image::new_owned(pixels, 32, 32)),
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn key(label: &str) -> String {
    format!(
        "dimensions:{}",
        if label.starts_with("chat-") {
            "chat"
        } else {
            label
        }
    )
}
pub fn remember(window: &tauri::Window) {
    if window.is_maximized().unwrap_or(true) || window.is_minimized().unwrap_or(true) {
        return;
    }
    if let (Some(state), Ok(size), Ok(scale)) = (
        window.try_state::<Arc<Lanword>>(),
        window.inner_size(),
        window.scale_factor(),
    ) {
        let size = size.to_logical::<u32>(scale);
        if size.width >= 300 && size.height >= 300 {
            if let Ok(bytes) = serde_json::to_vec(&(size.width, size.height)) {
                let _ = state
                    .store
                    .lock()
                    .unwrap()
                    .put(&key(window.label()), &bytes);
            }
        }
    }
}
pub fn restore(window: &WebviewWindow) {
    let state = window.state::<Arc<Lanword>>();
    let store = state.store.lock().unwrap();
    let saved = store.config(&key(window.label())).ok().flatten();
    let top = store.settings().is_ok_and(|s| s.always_on_top);
    drop(store);
    let _ = window.set_always_on_top(top);
    if let Some((w, h)) = saved.and_then(|v| serde_json::from_slice::<(u32, u32)>(&v).ok()) {
        if let Ok(Some(m)) = window.current_monitor() {
            let area = m.work_area().size.to_logical::<u32>(m.scale_factor());
            let _ = window.set_size(tauri::LogicalSize::new(
                w.min(area.width),
                h.min(area.height.saturating_sub(42)),
            ));
        }
    }
}

#[cfg(windows)]
pub fn toast(
    app: &AppHandle,
    peer: &str,
    title: &str,
    body: &str,
    fa: bool,
) -> windows::core::Result<()> {
    use windows::{
        Data::Xml::Dom::XmlDocument,
        Foundation::{IPropertyValue, TypedEventHandler},
        UI::Notifications::*,
        core::{HSTRING, IInspectable, Interface},
    };
    fn escape(s: &str) -> String {
        s.chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .collect::<String>()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }
    let (prompt, send) = if fa {
        ("پاسخ بنویسید", "ارسال")
    } else {
        ("Write a reply", "Send")
    };
    let xml = format!(
        r#"<toast launch="open"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual><actions><input id="reply" type="text" placeHolderContent="{prompt}"/><action content="{send}" arguments="send" hint-inputId="reply" activationType="foreground"/></actions><audio silent="true"/></toast>"#,
        escape(title),
        escape(body)
    );
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(
        &app.config().identifier,
    ))?;
    let app = app.clone();
    let peer = peer.to_owned();
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
        move |_, args| {
            let Some(obj) = args.as_ref() else {
                return Ok(());
            };
            let args = obj.cast::<ToastActivatedEventArgs>()?;
            let text = if args.Arguments()?.to_string() == "send" {
                Some(
                    args.UserInput()?
                        .Lookup(&HSTRING::from("reply"))?
                        .cast::<IPropertyValue>()?
                        .GetString()?
                        .to_string(),
                )
            } else {
                None
            };
            tauri::async_runtime::spawn(activate(app.clone(), peer.clone(), text));
            Ok(())
        },
    ))?;
    notifier.Show(&toast)
}

#[cfg(windows)]
pub async fn activate(app: AppHandle, peer: String, text: Option<String>) {
    let state = app.state::<Arc<Lanword>>();
    if let Some(text) = text.filter(|s| !s.trim().is_empty()) {
        let result = if rooms::is_shared(&peer) {
            commands::send_shared(app.clone(), state.clone(), peer.clone(), text.clone(), None)
        } else {
            commands::send_message(app.clone(), state.clone(), peer.clone(), text.clone(), None)
        };
        if result.is_ok() {
            return;
        }
        let fa = state
            .store
            .lock()
            .unwrap()
            .settings()
            .is_ok_and(|s| matches!(s.language, crate::model::Language::Fa));
        let _ = app.emit_to(
            "main",
            "lanword-banner",
            (
                &peer,
                "Lanword",
                if fa {
                    "ارسال پاسخ ناموفق بود"
                } else {
                    "Reply failed"
                },
            ),
        );
    }
    let _ = commands::open_chat(app.clone(), state, peer).await;
}
