//! Aethr Flow — Tauri shell.
//!
//! Responsibilities: window/tray lifecycle, wiring commands, and owning the
//! recorder. Text processing lives in `aethr-rules`; the runtime composition
//! lives in `pipeline`.

mod commands;
mod hotkeys;
mod pipeline;
mod platform;
mod state;
mod trigger;

use std::sync::Arc;

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager,
};

use pipeline::Recorder;
use platform::hotkey::HotkeyEvent;
use state::{AppState, Shared};

use aethr_core::settings::{Settings, TriggerMode};

/// Owns the live toggle registration so the hotkey can change without restart.
pub struct Hotkeys(pub Arc<hotkeys::HotkeyController>);

/// Read settings and make the two listeners match them.
///
/// Toggle mode registers `settings.hotkey` and turns the push-to-talk hook off;
/// push-to-talk mode does the reverse. An unregisteable combination disables
/// that mechanism rather than falling back to something the user did not ask
/// for — a silent fallback is how a bare spacebar once became a global hotkey.
pub fn apply_hotkeys(app: &tauri::AppHandle) {
    let settings = match app.state::<Shared>().lock() {
        Ok(guard) => guard.settings.clone(),
        Err(_) => Settings::default(),
    };

    let controller = app.state::<Hotkeys>();

    if settings.mode == TriggerMode::Toggle {
        match crate::platform::hotkey_binding(&settings.hotkey.mods, &settings.hotkey.key) {
            Some((mods, vk)) => {
                if let Err(e) = controller.0.rebind(mods, vk) {
                    let _ = app.emit("aethr://hotkey-error", e);
                }
            }
            None => {
                let _ = controller.0.disable();
                let _ = app.emit(
                    "aethr://hotkey-error",
                    "that shortcut needs a modifier and a normal key",
                );
            }
        }
    } else {
        let _ = controller.0.disable();
    }

    let ptt_vk = crate::platform::key_to_vk(&settings.ptt_key);
    crate::platform::hotkey::configure_ptt(
        ptt_vk.unwrap_or(0xA3),
        settings.mode == TriggerMode::PushToTalk && ptt_vk.is_some(),
    );
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(Shared::new(AppState::load()))
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::get_profiles,
            commands::update_profile,
            commands::list_dictations,
            commands::delete_dictation,
            commands::pin_dictation,
            commands::clear_history,
            commands::export_history,
            commands::list_terms,
            commands::add_term,
            commands::remove_term,
            commands::list_snippets,
            commands::add_snippet,
            commands::remove_snippet,
            commands::get_stats,
            commands::list_mics,
            commands::test_mic,
            commands::get_context,
            commands::data_dir_path,
            commands::open_settings,
            commands::open_url,
            commands::quit_app,
            commands::set_overlay_visible,
            commands::complete_onboarding,
            commands::inject_text,
            commands::start_dictation,
            commands::stop_dictation,
            commands::is_recording,
            commands::model_status,
            commands::model_runtime,
            commands::download_models,
            commands::download_model,
            commands::open_models_folder,
            commands::known_apps,
            commands::set_app_override,
        ])
        .setup(|app| {
            // The recognizer is built once and shared by the hotkey loop and
            // the UI's own start/stop buttons.
            app.manage(Recorder::new(
                pipeline::build_engine_for(app.handle()),
                pipeline::build_cleaner(),
            ));

            position_overlay(app.handle());
            build_tray(app.handle())?;
            start_hotkeys(app.handle());

            // The bar floats over other people's windows. It must never take a
            // click, a focus, or a rectangle of the screen away from them.
            if let Some(win) = app.get_webview_window("overlay") {
                // Hover controls need mouse events, so the window is clickable;
                // it is sized to the pill itself (360x84) and never activates.
                let _ = win.set_focusable(false);
            }

            // First run: welcome instead of a dashboard nobody asked for.
            let onboarded = state::persist::data_dir().join("onboarded").exists();
            if !onboarded {
                if let Some(settings) = app.get_webview_window("settings") {
                    let _ = settings.hide();
                }
                if let Some(welcome) = app.get_webview_window("onboarding") {
                    let _ = welcome.show();
                    let _ = welcome.set_focus();
                }
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Aethr Flow");
}

/// Bottom-centre, slightly above the taskbar, on the monitor the user is on.
fn position_overlay(app: &tauri::AppHandle) {
    let Some(win) = app.get_webview_window("overlay") else {
        return;
    };
    let Ok(Some(monitor)) = win.current_monitor() else {
        return;
    };
    let size = win
        .outer_size()
        .unwrap_or(tauri::PhysicalSize::new(360, 84));
    let m_pos = monitor.position();
    let m_size = monitor.size();

    let x = m_pos.x + (m_size.width as i32 - size.width as i32) / 2;
    let y = m_pos.y + m_size.height as i32 - size.height as i32 - 10;
    let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
}

fn build_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Aethr", true, None::<&str>)?;
    let bar = MenuItem::with_id(app, "bar", "Show voice bar", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Aethr Flow", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &bar, &quit])?;

    let mut builder = TrayIconBuilder::with_id("aethr")
        .tooltip("Aethr Flow — offline dictation")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => {
                if let Some(win) = app.get_webview_window("settings") {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
            "bar" => {
                if let Some(win) = app.get_webview_window("overlay") {
                    let _ = win.show();
                    let _ = win.set_focus();
                    let _ = app.emit("aethr://overlay-shown", ());
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(win) = app.get_webview_window("settings") {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

/// One channel, one consumer: hotkey events never touch app state directly.
fn start_hotkeys(app: &tauri::AppHandle) {
    let (tx, rx) = std::sync::mpsc::channel::<HotkeyEvent>();

    // Start with nothing registered. `apply_hotkeys` installs whatever the
    // settings actually ask for, and can do it again later without a restart.
    let controller = hotkeys::HotkeyController::spawn((0, 0), tx.clone());
    app.manage(Hotkeys(Arc::new(controller)));

    platform::hotkey::spawn_push_to_talk_listener(tx);

    let handle = app.clone();
    std::thread::spawn(move || {
        let mut trigger = trigger::Trigger::new();
        while let Ok(event) = rx.recv() {
            match event {
                HotkeyEvent::Toggle => pipeline::toggle(&handle),
                HotkeyEvent::PushDown => trigger.down(&handle),
                HotkeyEvent::PushUp => trigger.up(&handle),
                HotkeyEvent::RegistrationFailed(message) => {
                    let _ = handle.emit("aethr://hotkey-error", message);
                }
            }
        }
    });

    apply_hotkeys(app);
}
