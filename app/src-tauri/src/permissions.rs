//! macOS authorization is owned by the OS, never cached in settings.
use serde::{Deserialize, Serialize};
use std::ffi::{c_char, CString};
use tauri::{AppHandle, Emitter};

extern "C" {
    fn mia_mic_authorized() -> bool;
    fn mia_configure_mic(back: *const c_char, help: *const c_char) -> bool;
    fn mia_guide_accessibility(back: *const c_char, help: *const c_char) -> bool;
}

#[derive(Clone, Copy, Serialize)]
pub struct Permissions {
    microphone: bool,
    accessibility: bool,
}

impl Permissions {
    pub fn ready(self) -> bool {
        self.microphone && self.accessibility
    }
}

pub fn current() -> Permissions {
    Permissions {
        microphone: unsafe { mia_mic_authorized() },
        accessibility: crate::macos::accessibility_trusted(),
    }
}

pub fn require_capture(app: &AppHandle) -> Result<(), String> {
    let status = current();
    if status.ready() {
        return Ok(());
    }
    let hub = app.clone();
    // Never refocus synchronously inside the global shortcut plugin lock.
    std::thread::spawn(move || {
        let main = hub.clone();
        let _ = hub.run_on_main_thread(move || {
            crate::tray::show_main(&main);
            let _ = main.emit_to("main", "permissions://blocked", status);
        });
    });
    Err("Dictation blocked. Check Microphone and Accessibility in MIA.".into())
}

/// Read both grants without opening a prompt or starting an audio stream.
#[tauri::command]
pub fn permission_status() -> Result<Permissions, String> {
    Ok(current())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Permission {
    Microphone,
    Accessibility,
}

/// User-initiated setup. Synchronous Tauri commands run on the AppKit main thread.
/// Only localized labels cross IPC. The app path and Settings URLs are native.
#[tauri::command]
pub fn configure_permission(
    permission: Permission,
    back: String,
    help: String,
) -> Result<(), String> {
    let back = CString::new(back).map_err(|e| e.to_string())?;
    let help = CString::new(help).map_err(|e| e.to_string())?;
    let opened = match permission {
        Permission::Microphone => unsafe { mia_configure_mic(back.as_ptr(), help.as_ptr()) },
        Permission::Accessibility => unsafe {
            mia_guide_accessibility(back.as_ptr(), help.as_ptr())
        },
    };
    opened
        .then_some(())
        .ok_or_else(|| "Could not open System Settings".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_both_live_grants_allow_capture() {
        for (microphone, accessibility, allowed) in [
            (false, false, false),
            (false, true, false),
            (true, false, false),
            (true, true, true),
        ] {
            assert_eq!(
                Permissions {
                    microphone,
                    accessibility
                }
                .ready(),
                allowed
            );
        }
    }
}
