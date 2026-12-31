//! MIA — local voice-to-text dictation for Windows and macOS.
//!
//! Rust is the engine (see `CLAUDE.md` and `docs/specs/architecture.md`). This
//! file owns the Tauri bootstrap and the `#[tauri::command]` registry; see the
//! `invoke_handler!` block in `run()` for the live command set spanning the full
//! pipeline (audio, dictation, hotkey, stt, settings, dictionary, snippets, stats,
//! inject) plus the tray (which doubles as the recording indicator).

pub mod app_styles;
pub mod audio;
pub mod cleanup;
pub mod crispasr;
pub mod dictation;
pub mod dictionary;
pub mod history;
pub mod hotkey;
pub mod hud;
pub mod inject;
#[cfg(target_os = "macos")]
mod keystate_macos;
#[cfg(target_os = "macos")]
mod macos;
mod model_files;
pub mod persist;
pub mod power_resume;
mod process_tree;
pub mod settings;
pub mod snippets;
pub mod sounds;
pub mod stats;
pub mod stt;
pub mod stt_catalog;
pub mod text_match;
mod tinyasr_engine;
mod tinyasr_packs;
pub mod tray;
pub mod vad;
pub mod win32;
pub mod window_state;

use tauri::{Manager, WindowEvent};

/// Debug-only stderr tracing for the dictation pipeline. The shipped GUI has no
/// attached console, so these traces compile out of release builds; genuine
/// warnings (e.g. a failed hotkey registration) stay as plain `eprintln!`.
#[macro_export]
macro_rules! dlog {
    ($($arg:tt)*) => {{
        #[cfg(debug_assertions)]
        eprintln!($($arg)*);
        #[cfg(not(debug_assertions))]
        let _ = format_args!($($arg)*);
    }};
}

/// Return the running app version (compiled in from Cargo). Trivial by design —
/// it is the scaffold's IPC smoke test, called via the `appVersion()` wrapper
/// (`app/src/lib/app.ts`).
#[tauri::command]
fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// CLI flag the OS login entry passes (tauri-plugin-autostart args), marking a launch
/// the OS started rather than the user.
const AUTOSTART_ARG: &str = "--autostart";

fn launched_by_autostart() -> bool {
    std::env::args().any(|arg| arg == AUTOSTART_ARG)
}

/// Stay in the tray only for an OS login launch the user asked to keep minimized.
/// A manual launch always shows the Hub, and so does an unfinished onboarding — the
/// wizard must never be hidden behind the tray on first run.
fn should_start_hidden(by_autostart: bool, general: &settings::GeneralSettings) -> bool {
    by_autostart
        && general.launch_at_login
        && general.start_minimized
        && general.onboarding_completed
}

/// Show the (initially hidden) Hub, or keep MIA tray-only — on macOS that also drops
/// the Dock icon, matching close-to-tray.
fn reveal_main_window(app: &tauri::AppHandle, start_hidden: bool) {
    if !start_hidden {
        tray::show_main(app);
        return;
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    #[cfg(target_os = "macos")]
    macos::set_dock_icon_visible(app, false);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // The warm speech engine (whisper-server or CrispASR) lives once in managed
        // state, shared across every utterance (ADR-004) — never a cold spawn per utterance.
        .manage(stt::SttState::default())
        .manage(audio::CaptureState::default())
        // Focused-app captured at session start → per-app style + UIPI checks (dictation.rs).
        .manage(dictation::FocusContext::default())
        // Disk-backed state is managed up-front with defaults so commands are
        // race-proof: the packaged webview loads from disk faster than the dev
        // server, so the frontend can `invoke` before `setup` runs. Managing here
        // (not in `setup`) guarantees the state exists before any IPC; `setup`
        // then hydrates each from disk once the app handle is available.
        .manage(settings::SettingsState::new(settings::Settings::default()))
        .manage(hotkey::HotkeyRuntime::new(hotkey::HotkeyConfig::default()))
        .manage(stats::StatsState::new(stats::UsageStats::default()))
        .manage(dictionary::DictState::new(
            Vec::new(),
            dictionary::DictSettings::default(),
        ))
        .manage(history::HistoryState::new(Vec::new()))
        .manage(snippets::SnippetState::new(Vec::new()))
        // Global push-to-talk: the plugin delivers key edges; the handler runs the
        // pure reducer and emits `dictation://intent` for the frontend (hotkey.rs).
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    hotkey::on_shortcut(
                        app,
                        shortcut,
                        matches!(
                            event.state,
                            tauri_plugin_global_shortcut::ShortcutState::Pressed
                        ),
                    );
                })
                .build(),
        )
        // Launch-at-login (Windows registry Run key). The toggle lives in settings;
        // we enable/disable to match it at startup and on change (settings.rs).
        // The login entry carries AUTOSTART_ARG so startup can tell an OS launch from a
        // manual one (only the former honours "Start minimized").
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_ARG]),
        ))
        // Signed in-app auto-update (GitHub Releases + minisign-verified latest.json,
        // ADR-009). `process` provides the relaunch into the freshly-installed version.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            // `shadow: false` removes the Win11 DWM top-line artifact, so request
            // rounded corners explicitly for the frameless main window.
            win32::apply_main_window_rounded_corners(app.handle());
            // macOS gates synthetic input (the paste) behind Accessibility trust. Ask at
            // every launch while it is missing — not mid-dictation (inject.rs only reports
            // it). With a stable signing identity the grant survives updates, so a trusted
            // install never sees this again (macos.rs).
            #[cfg(target_os = "macos")]
            macos::accessibility_trusted(true);
            // Load preferences once at startup; failure-safe (defaults on a missing
            // or corrupt file, never a startup failure — settings.rs Rule 4/5).
            // Hydrate the already-managed (default) state from disk now that the
            // app handle exists. Failure-safe (defaults on a missing or corrupt
            // file, never a startup failure — settings.rs Rule 4/5).
            let loaded = settings::load_settings(app.handle());
            let hk_cfg = loaded.hotkey.clone();
            let launch_at_login = loaded.general.launch_at_login;
            let start_hidden = should_start_hidden(launched_by_autostart(), &loaded.general);
            let startup_model = loaded.model.model.clone();
            app.state::<settings::SettingsState>().hydrate(loaded);
            // Sync the OS autostart entry to the saved preference (best-effort).
            {
                use tauri_plugin_autostart::ManagerExt;
                let mgr = app.autolaunch();
                let _ = if launch_at_login {
                    mgr.enable()
                } else {
                    mgr.disable()
                };
            }
            // Global PTT hotkey runtime + best-effort startup registration (Rule 14).
            app.state::<hotkey::HotkeyRuntime>().hydrate(hk_cfg.clone());
            hotkey::register_initial(app.handle(), &hk_cfg);
            // Self-healing PTT registration (hotkeys.md Rule 15). Windows can silently
            // drop the RegisterHotKey routing (an IME/TSF arming Ctrl+Space, a sleep/lock
            // transition, a brief grab by another app); MIA registers only once above, so
            // without recovery the hotkey stays dead until restart. An idle tick re-claims
            // the chord periodically, and a resume/unlock watcher re-claims it immediately.
            hotkey::start_self_heal(app.handle());
            hotkey::start_windows_key_polling(app.handle());
            power_resume::start(app.handle());
            // Local-only usage stats (never uploaded, ADR-001).
            let stats = stats::load_stats(app.handle());
            app.state::<stats::StatsState>().hydrate(stats);
            // Custom dictionary (personal vocabulary) — loaded from dictionary.json.
            let (dict_entries, dict_settings) = dictionary::load_dictionary(app.handle());
            app.state::<dictionary::DictState>()
                .hydrate(dict_entries, dict_settings);
            let history = history::load_history(app.handle());
            app.state::<history::HistoryState>().hydrate(history);
            // Voice-triggered snippets — loaded from snippets.json.
            let snips = snippets::load_snippets(app.handle());
            app.state::<snippets::SnippetState>().hydrate(snips);
            // System tray (Open / Quit). MIA runs in the tray; the tray icon can also
            // serve as the dictation recording indicator (tray::reflect_phase, driven by
            // dictation.rs) when the user picks the "tray"/"both" indicator option.
            tray::init(app.handle())?;
            // Restore the Hub window's last normal bounds/maximized state after
            // settings and tray setup, before long-running background warmup.
            window_state::restore_main_window(app.handle());
            // The main window is created hidden (tauri.conf.json) so a login launch to
            // the tray never flashes the Hub; every other launch reveals it here.
            reveal_main_window(app.handle(), start_hidden);
            // Dock the floating, click-through, always-on-top mic HUD overlay window
            // (driven by the engine's `hud://state` events — see hud.rs / dictation.rs).
            hud::setup_hud(app.handle());
            stt::warm_model_in_background(app.handle().clone(), startup_model);
            // Audio feedback thread — device opened once here so on_start/on_end
            // are instant (no per-call device init latency).
            sounds::init();
            Ok(())
        })
        // Close-to-tray: closing the Hub hides it instead of quitting — MIA keeps
        // running in the tray so the global PTT hotkey stays live (tray-and-hud.md).
        // Only the "main" window is intercepted; the click-through HUD is untouched.
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    let _ = window_state::save_main_window_bounds(window);
                    api.prevent_close();
                    let _ = window.hide();
                    #[cfg(target_os = "macos")]
                    macos::set_dock_icon_visible(window.app_handle(), false);
                }
                WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                    let _ = window_state::save_main_window_bounds(window);
                }
                // Returning to the Hub is a cheap, natural moment to re-claim the PTT
                // chord if its OS routing was silently dropped (hotkeys.md Rule 15).
                WindowEvent::Focused(true) => hotkey::request_reregister(window.app_handle()),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            app_version,
            audio::list_input_devices,
            audio::test_microphone,
            audio::open_mic_privacy,
            dictation::start_dictation,
            dictation::stop_dictation,
            dictation::cancel_dictation,
            hotkey::register_hotkey,
            hotkey::unregister_hotkey,
            hotkey::update_hotkey,
            hotkey::get_hotkey,
            hotkey::sample_hotkey_recording,
            dictionary::dict_list,
            dictionary::dict_add,
            dictionary::dict_update,
            dictionary::dict_remove,
            dictionary::dict_settings_get,
            dictionary::dict_settings_set,
            history::list_history,
            history::copy_history_entry,
            history::delete_history_entry,
            history::clear_history,
            history::export_history,
            settings::get_settings,
            settings::update_settings,
            settings::reset_settings,
            snippets::list_snippets,
            snippets::upsert_snippet,
            snippets::delete_snippet,
            snippets::preview_expansion,
            stats::get_stats,
            stats::reset_stats,
            stt::list_whisper_models,
            stt::download_whisper_model,
            stt::cancel_whisper_model_download,
            stt::delete_whisper_model,
            stt::gpu_engine_status,
            stt::download_gpu_engine,
            stt::download_cohere_gpu_engine,
            stt::warm_status,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(on_run_event);
}

/// App-lifecycle events the window handler can't see. On macOS, Cmd+Q / the app menu's
/// Quit bypass the tray's `quit_app`, so the warm speech engine is stopped here too
/// (`Drop` does not run on exit); and reopening the app (Dock click, or launching it
/// again from Finder while the Hub is hidden in the menu bar) must bring the Hub back.
fn on_run_event(app: &tauri::AppHandle, event: tauri::RunEvent) {
    match event {
        tauri::RunEvent::Exit => {
            if let Some(stt) = app.try_state::<stt::SttState>() {
                let _ = stt::unload(&stt);
            }
        }
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen { .. } => tray::show_main(app),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::should_start_hidden;
    use crate::settings::GeneralSettings;

    fn login_minimized() -> GeneralSettings {
        GeneralSettings {
            launch_at_login: true,
            start_minimized: true,
            onboarding_completed: true,
            ..Default::default()
        }
    }

    #[test]
    fn login_launch_with_start_minimized_stays_in_tray() {
        assert!(should_start_hidden(true, &login_minimized()));
    }

    #[test]
    fn manual_launch_always_shows_the_hub() {
        assert!(!should_start_hidden(false, &login_minimized()));
    }

    #[test]
    fn login_launch_shows_the_hub_when_start_minimized_is_off() {
        let general = GeneralSettings { start_minimized: false, ..login_minimized() };
        assert!(!should_start_hidden(true, &general));
    }

    #[test]
    fn unfinished_onboarding_is_never_hidden() {
        let general = GeneralSettings { onboarding_completed: false, ..login_minimized() };
        assert!(!should_start_hidden(true, &general));
    }

    #[test]
    fn stale_autostart_entry_shows_the_hub_when_launch_at_login_is_off() {
        let general = GeneralSettings { launch_at_login: false, ..login_minimized() };
        assert!(!should_start_hidden(true, &general));
    }
}
