//! macOS-only platform glue that has no Windows counterpart.
//!
//! The permission guide owns startup checks. Keep a final trust check at paste time
//! in case access was revoked during a recording.

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
}

pub fn accessibility_trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

/// User-presentable error for an injection attempted without Accessibility trust.
pub const ACCESSIBILITY_REQUIRED: &str = "MIA needs Accessibility permission to type into other apps. \
     Enable MIA in System Settings → Privacy & Security → Accessibility, then try again.";

/// Close-to-tray on macOS: while the Hub is hidden MIA should live only in the menu bar,
/// like Windows' tray-only state. `Accessory` drops the Dock icon and the Cmd+Tab entry;
/// `Regular` brings them back when the Hub is shown again. The HUD is unaffected — an
/// accessory app's windows still draw. Best-effort: a failure leaves the icon as it was.
pub fn set_dock_icon_visible(app: &tauri::AppHandle, visible: bool) {
    let policy = if visible {
        tauri::ActivationPolicy::Regular
    } else {
        tauri::ActivationPolicy::Accessory
    };
    let _ = app.set_activation_policy(policy);
}
