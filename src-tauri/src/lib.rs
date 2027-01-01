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

use std::sync::atomic::{AtomicBool, Ordering};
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
pub struct OverlayVisibility(pub AtomicBool);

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
    // Defensive: the loader normalises to Caps Lock, but a hand-edited file or
    // a patch could still name a key Windows cannot listen for. Say so instead
    // of silently arming nothing.
    if settings.mode == TriggerMode::PushToTalk && ptt_vk.is_none() {
        let _ = app.emit(
            "aethr://hotkey-error",
            format!(
                "\"{}\" is not a key Aethr can listen for — choose Caps Lock.",
                settings.ptt_key
            ),
        );
    }
    crate::platform::hotkey::configure_ptt(
        ptt_vk.unwrap_or(0xA3),
        settings.mode == TriggerMode::PushToTalk && ptt_vk.is_some(),
    );
}

pub fn run() {
    let overlay_visible = !state::persist::data_dir().join("overlay-hidden").exists();
    tauri::Builder::default()
        // One process only. A second launch focuses the existing window
        // instead of registering a duplicate tray icon and hotkey.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("settings") {
                let _ = win.show();
                let _ = win.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .manage(Shared::new(AppState::load()))
        .manage(OverlayVisibility(AtomicBool::new(overlay_visible)))
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::get_profiles,
            commands::update_profile,
            commands::list_dictations,
            commands::delete_dictation,
            commands::pin_dictation,
            commands::clear_history,
            commands::delete_everything,
            commands::export_history,
            commands::list_terms,
            commands::add_term,
            commands::remove_term,
            commands::list_snippets,
            commands::add_snippet,
            commands::remove_snippet,
            commands::get_stats,
            commands::preview_output,
            commands::paste_dictation,
            commands::list_mics,
            commands::test_mic,
            commands::get_context,
            commands::data_dir_path,
            commands::open_settings,
            commands::open_url,
            commands::quit_app,
            commands::set_overlay_visible,
            commands::set_overlay_phase,
            commands::cancel_dictation,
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
            commands::clear_app_overrides,
        ])
        .setup(|app| {
            // The recognizer is built once and shared by the hotkey loop and
            // the UI's own start/stop buttons.
            app.manage(Recorder::new(
                pipeline::build_engine_for(app.handle()),
                pipeline::build_cleaner(),
            ));

            position_overlay(app.handle(), "idle");
            if app.state::<OverlayVisibility>().0.load(Ordering::SeqCst) {
                reveal_overlay(app.handle(), "idle");
            }
            build_tray(app.handle())?;
            start_hotkeys(app.handle());

            // The launch-at-login toggle and the Run key have to agree, including
            // for an existing install whose exe path changed.
            let launch = app
                .state::<Shared>()
                .lock()
                .map(|s| s.settings.launch_at_login)
                .unwrap_or(false);
            if let Err(err) = crate::platform::startup::set_enabled(launch) {
                let _ = std::fs::write(state::persist::data_dir().join("startup-error.txt"), err);
            }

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
pub(crate) fn reveal_overlay(app: &tauri::AppHandle, phase: &str) {
    app.state::<OverlayVisibility>()
        .0
        .store(true, Ordering::SeqCst);
    let _ = std::fs::remove_file(state::persist::data_dir().join("overlay-hidden"));
    position_overlay(app, phase);
    if let Some(win) = app.get_webview_window("overlay") {
        let _ = win.set_focusable(false);
        let _ = win.set_ignore_cursor_events(!overlay_interactive(phase));
        let _ = win.show();
    }
}

pub(crate) fn maybe_reveal_overlay(app: &tauri::AppHandle, phase: &str) {
    position_overlay(app, phase);
    if app.state::<OverlayVisibility>().0.load(Ordering::SeqCst) {
        if let Some(win) = app.get_webview_window("overlay") {
            let _ = win.set_focusable(false);
            let _ = win.set_ignore_cursor_events(!overlay_interactive(phase));
            let _ = win.show();
        }
    }
}

pub(crate) fn resize_overlay(app: &tauri::AppHandle, phase: &str) {
    position_overlay(app, phase);
    if let Some(win) = app.get_webview_window("overlay") {
        // Only live phases with usable controls accept the pointer. The bar
        // floats over other apps: a transcribing or done pill must never eat a
        // click meant for the window underneath.
        let _ = win.set_ignore_cursor_events(!overlay_interactive(phase));
        let _ = win.set_focusable(false);
    }
}

fn position_overlay(app: &tauri::AppHandle, phase: &str) {
    let Some(win) = app.get_webview_window("overlay") else {
        return;
    };
    let Some(work) = platform::context::foreground_work_area() else {
        // Avoid moving it to an unrelated display if Windows cannot identify
        // the foreground application's monitor.
        return;
    };
    let logical = overlay_size(phase);
    let scale = win
        .monitor_from_point(
            (work.left as f64 + work.right as f64) / 2.0,
            (work.top as f64 + work.bottom as f64) / 2.0,
        )
        .ok()
        .flatten()
        .map(|monitor| monitor.scale_factor())
        .unwrap_or_else(|| win.scale_factor().unwrap_or(1.0));
    let size = tauri::PhysicalSize::new(
        (logical.0 * scale).round().max(1.0) as u32,
        (logical.1 * scale).round().max(1.0) as u32,
    );
    let _ = win.set_size(size);
    let actual = win.outer_size().unwrap_or(size);
    let position = overlay_position(work, (actual.width, actual.height), scale);
    let _ = win.set_position(tauri::PhysicalPosition::new(position.0, position.1));
}

fn overlay_size(phase: &str) -> (f64, f64) {
    match phase {
        "idle" => (76.0, 22.0),
        // The frontend reports "listening" while the microphone is live, so it
        // has to match "recording"; otherwise the pill opens at the long
        // transcription width.
        "recording" | "listening" => (156.0, 36.0),
        _ => (250.0, 36.0),
    }
}

/// Whether the native overlay window should accept mouse input for `phase`.
///
/// Only phases whose buttons are usable need the pointer. Everything else —
/// idle, and the transient transcribing/formatting/cleaning/done states — is
/// click-through so the floating bar never steals a click from another app.
fn overlay_interactive(phase: &str) -> bool {
    matches!(phase, "recording" | "listening" | "error" | "blocked")
}

fn overlay_position(work: platform::context::WorkArea, size: (u32, u32), scale: f64) -> (i32, i32) {
    let gap = (12.0 * scale).round() as i64;
    let left = work.left as i64;
    let top = work.top as i64;
    let right = work.right as i64;
    let bottom = work.bottom as i64;
    let width = size.0 as i64;
    let height = size.1 as i64;
    let x = ((left + right - width) / 2).clamp(left, (right - width).max(left));
    let y = (bottom - height - gap).clamp(top, (bottom - height).max(top));
    (x as i32, y as i32)
}

#[cfg(test)]
mod overlay_placement_tests {
    use super::{overlay_interactive, overlay_position, overlay_size, platform::context::WorkArea};

    #[test]
    fn listening_uses_the_compact_recording_width() {
        assert_eq!(overlay_size("recording"), (156.0, 36.0));
        assert_eq!(overlay_size("listening"), (156.0, 36.0));
        assert_eq!(overlay_size("idle"), (76.0, 22.0));
        assert_eq!(overlay_size("transcribing"), (250.0, 36.0));
        assert_eq!(overlay_size("done"), (250.0, 36.0));
    }

    #[test]
    fn only_live_and_actionable_phases_take_pointer_input() {
        for phase in ["recording", "listening", "error", "blocked"] {
            assert!(overlay_interactive(phase), "{phase} should be clickable");
        }
        for phase in ["idle", "transcribing", "formatting", "cleaning", "done", ""] {
            assert!(!overlay_interactive(phase), "{phase} must be click-through");
        }
    }

    #[test]
    fn centers_above_work_area_with_negative_monitor_origin_and_dpi_gap() {
        let position = overlay_position(
            WorkArea {
                left: -1920,
                top: -200,
                right: 0,
                bottom: 880,
            },
            (375, 54),
            1.5,
        );
        assert_eq!(position, (-1147, 808));
        assert_eq!(880 - (position.1 + 54), 18);
    }

    #[test]
    fn centers_inside_work_area_regardless_of_docked_taskbar_edge() {
        // Windows rcWork has already removed a taskbar docked to each edge.
        let cases = [
            (
                WorkArea {
                    left: 0,
                    top: 0,
                    right: 1920,
                    bottom: 1040,
                },
                (835, 992),
            ),
            (
                WorkArea {
                    left: 0,
                    top: 40,
                    right: 1920,
                    bottom: 1080,
                },
                (835, 1032),
            ),
            (
                WorkArea {
                    left: 80,
                    top: 0,
                    right: 1920,
                    bottom: 1080,
                },
                (875, 1032),
            ),
            (
                WorkArea {
                    left: 0,
                    top: 0,
                    right: 1840,
                    bottom: 1080,
                },
                (795, 1032),
            ),
        ];
        for (work, expected) in cases {
            let position = overlay_position(work, (250, 36), 1.0);
            assert_eq!(position, expected);
            assert_eq!(work.bottom - (position.1 + 36), 12);
        }
    }

    #[test]
    fn clamps_when_the_window_is_larger_than_a_small_work_area() {
        assert_eq!(
            overlay_position(
                WorkArea {
                    left: -20,
                    top: -10,
                    right: 80,
                    bottom: 30,
                },
                (250, 36),
                1.0,
            ),
            (-20, -10)
        );
    }
}

fn build_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Aethr", true, None::<&str>)?;
    let bar = MenuItem::with_id(app, "bar", "Show voice bar", true, None::<&str>)?;
    let paste = MenuItem::with_id(
        app,
        "paste",
        "Paste last dictation (Ctrl+Alt+V)",
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", "Quit Aethr Flow", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &bar, &paste, &quit])?;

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
                if app.get_webview_window("overlay").is_some() {
                    app.state::<OverlayVisibility>()
                        .0
                        .store(true, Ordering::SeqCst);
                    reveal_overlay(app, "idle");
                    let _ = app.emit("aethr://overlay-shown", ());
                }
            }
            "paste" => {
                let handle = app.clone();
                std::thread::spawn(move || {
                    let _ = pipeline::paste_last(&handle);
                });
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

    platform::hotkey::spawn_push_to_talk_listener(tx.clone());
    platform::hotkey::spawn_paste_last_listener(tx);

    let handle = app.clone();
    std::thread::spawn(move || {
        let mut trigger = trigger::Trigger::new();
        let mut discard_push_downs_through: Option<std::time::Instant> = None;
        while let Ok(event) = rx.recv() {
            let event_started = std::time::Instant::now();
            match event {
                HotkeyEvent::Toggle => pipeline::toggle(&handle),
                HotkeyEvent::PasteLast => {
                    // Re-pasting can take a moment (or wait out a clipboard
                    // handoff); keep the Caps Lock consumer responsive.
                    let handle = handle.clone();
                    std::thread::spawn(move || {
                        let _ = pipeline::paste_last(&handle);
                    });
                }
                HotkeyEvent::PushDown(at) => {
                    // Preserve ordinary quick taps even when the OS hook gets
                    // ahead of this consumer. Drop only downs timestamped
                    // before a preceding slow lifecycle handler completed.
                    if !discard_queued_push_down(at, discard_push_downs_through) {
                        trigger.down(&handle, at);
                    }
                }
                HotkeyEvent::PushUp(at) => trigger.up(&handle, at),
                HotkeyEvent::RegistrationFailed(message) => {
                    let _ = handle.emit("aethr://hotkey-error", message);
                }
            }
            if event_started.elapsed() >= std::time::Duration::from_millis(50) {
                discard_push_downs_through = Some(std::time::Instant::now());
            }
        }
    });

    apply_hotkeys(app);
}

fn discard_queued_push_down(
    event_at: std::time::Instant,
    discard_through: Option<std::time::Instant>,
) -> bool {
    discard_through.is_some_and(|until| event_at <= until)
}

#[cfg(test)]
mod hotkey_queue_tests {
    use super::discard_queued_push_down;
    use std::time::{Duration, Instant};

    #[test]
    fn ordinary_quick_down_survives_os_hook_beating_consumer() {
        let down = Instant::now();
        // Physical key state is intentionally irrelevant: an ordinary tap may
        // be released before the receiver thread wakes up.
        assert!(!discard_queued_push_down(down, None));
    }

    #[test]
    fn down_queued_during_busy_handler_is_discarded_but_later_tap_is_kept() {
        let busy_started = Instant::now();
        let during_busy = busy_started + Duration::from_millis(10);
        let after_busy = busy_started + Duration::from_millis(60);
        let completed = busy_started + Duration::from_millis(50);
        assert!(discard_queued_push_down(during_busy, Some(completed)));
        assert!(!discard_queued_push_down(after_busy, Some(completed)));
    }
}
