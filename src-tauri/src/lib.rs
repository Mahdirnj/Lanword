mod commands;
mod files;
mod local_test;
mod model;
mod network;
mod rooms;
mod storage;
mod transport;

use local_test::LocalTest;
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
    let local_test = LocalTest::from_args();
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
        .setup(move |app| {
            let root = app.path().app_local_data_dir()?;
            let store = match local_test {
                Some(test) => test.store(&root),
                None => storage::Store::open(root).map(|mut store| {
                    if let Ok(downloads) = app.path().download_dir() {
                        store.default_download_directory = downloads.join("Lanword");
                    }
                    store
                }),
            };
            let state = match store.and_then(|store| Lanword::new(store, local_test)) {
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
            if let Some(test) = local_test {
                if let Some(window) = app.get_webview_window("main") {
                    test.configure_window(&window)?;
                }
                return Ok(());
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
                        if state.local_test.is_some() {
                            state.stop();
                            let app = window.app_handle().clone();
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_millis(330));
                                app.exit(0);
                            });
                        } else {
                            let _ = window.hide();
                        }
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::snapshot,
            commands::timeline,
            commands::set_settings,
            commands::choose_download_directory,
            commands::set_presence,
            commands::send_message,
            commands::broadcast_message,
            commands::create_room,
            commands::edit_room,
            commands::remove_room,
            commands::send_shared,
            commands::read_messages,
            commands::active_chat,
            commands::open_chat,
            commands::show_ready_chat,
            commands::close_chat_window,
            commands::preference,
            commands::offer_file,
            commands::decide_file,
            commands::preview,
            commands::open_attachment,
            commands::reveal_file,
            commands::backup,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Lanword");
}
