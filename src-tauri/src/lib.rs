mod commands;
mod model;
mod network;
mod storage;
mod transport;

use model::Presence;
use network::Lanword;
use std::{sync::Arc, time::Duration};
use tauri::{
    AppHandle, Manager, WindowEvent,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("local-navigation")
                .on_navigation(|_, url| {
                    matches!(
                        (url.scheme(), url.host_str()),
                        ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
                    ) || (cfg!(debug_assertions)
                        && url.scheme() == "http"
                        && url.host_str() == Some("localhost")
                        && url.port() == Some(1420))
                })
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .setup(|app| {
            let root = app.path().app_local_data_dir()?;
            let state = match storage::Store::open(root).and_then(Lanword::new) {
                Ok(state) => Arc::new(state),
                Err(error) => {
                    use tauri_plugin_dialog::DialogExt;
                    app.dialog()
                        .message(format!("Lanword could not open its local data.\n\n{error}"))
                        .title("Lanword")
                        .show(|_| {});
                    return Ok(());
                }
            };
            app.manage(state.clone());
            if let Err(error) = network::start(app.handle().clone(), state.clone()) {
                *state.network_error.lock().unwrap() = Some(error.to_string());
            }
            let open =
                MenuItem::with_id(app, "open", "Open Lanword / باز کردن", true, None::<&str>)?;
            let online = MenuItem::with_id(app, "online", "Online / آنلاین", true, None::<&str>)?;
            let away = MenuItem::with_id(app, "away", "Away / دور از سیستم", true, None::<&str>)?;
            let busy = MenuItem::with_id(app, "busy", "Busy / مشغول", true, None::<&str>)?;
            let offline = MenuItem::with_id(app, "offline", "Offline / آفلاین", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit / خروج", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &online, &away, &busy, &offline, &quit])?;
            let mut tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Lanword")
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| {
                    let value = match event.id().as_ref() {
                        "open" => {
                            show(app);
                            return;
                        }
                        "quit" => {
                            state.stop();
                            let app = app.clone();
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_millis(330));
                                app.exit(0);
                            });
                            return;
                        }
                        "online" => Presence::Online,
                        "away" => Presence::Away,
                        "busy" => Presence::Busy,
                        "offline" => Presence::Offline,
                        _ => return,
                    };
                    let _ = commands::presence(app, &state, value);
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if let Some(state) = window.try_state::<Arc<Lanword>>() {
                    state.active.lock().unwrap().remove(window.label());
                    if window.label() == "main"
                        && !state.stopping.load(std::sync::atomic::Ordering::Relaxed)
                    {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::snapshot,
            commands::timeline,
            commands::set_settings,
            commands::set_presence,
            commands::send_message,
            commands::read_messages,
            commands::active_chat,
            commands::open_chat,
            commands::preference,
            commands::offer_file,
            commands::decide_file,
            commands::preview,
            commands::save_file,
            commands::reveal_file,
            commands::backup,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Lanword");
}
