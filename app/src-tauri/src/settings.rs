//! User preferences + persistence (ADR-006, Phase 1) — the single `settings.json`
//! source of truth under the OS app-config dir. See `docs/specs/settings.md`.
//!
//! The decode/merge/validate/migrate logic is **pure and cargo-tested**
//! (`Settings::default`, `apply_patch`, `validate`, `migrate`, `parse_settings`);
//! the load/save commands wrap it with atomic file I/O. Load is **failure-safe**: a
//! missing file → defaults, a corrupt file → defaults + sidelined backup, never a
//! startup failure (Rule 5). `update_settings` applies the runtime side effects of the
//! changed groups: it re-registers the PTT hotkey, invalidates the warm model on a
//! model change, and keeps the OS launch-at-login entry in sync (all best-effort).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

/// Bumped when the on-disk shape changes; `migrate` upgrades older files (Rule 6).
pub const SCHEMA_VERSION: u32 = 2;
/// Cohere Nano: the best balance of accuracy, latency and size (`speech-to-text.md` §4).
/// Whisper Turbo where no CrispASR build is pinned (ADR-012).
const DEFAULT_MODEL_ID: &str =
    if crate::crispasr::SUPPORTED { "cohere-transcribe-2-nano" } else { WHISPER_MODEL_ID };
/// The one Whisper model MIA still offers.
const WHISPER_MODEL_ID: &str = "large-v3-turbo";
/// Sentinel for "follow the OS default input device" (Rule 11).
const DEFAULT_DEVICE: &str = "default";

fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}

// ─────────────────────────────────────────────────────────────────────────────
// The preferences tree (§4) — serde camelCase, every group defaults independently.
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum DefaultLanguage {
    #[default]
    Auto,
    Af,
    Am,
    Ar,
    As,
    Az,
    Ba,
    Be,
    Bg,
    Bn,
    Bo,
    Br,
    Bs,
    Ca,
    Ckb,
    Cs,
    Cy,
    Da,
    De,
    El,
    En,
    Es,
    Et,
    Eu,
    Fa,
    Fi,
    Fo,
    Fr,
    Gl,
    Gu,
    Ha,
    Haw,
    He,
    Hi,
    Hr,
    Ht,
    Hu,
    Hy,
    Id,
    Is,
    It,
    Ja,
    Jw,
    Ka,
    Kk,
    Km,
    Kmr,
    Kn,
    Ko,
    Ky,
    La,
    Lb,
    Ln,
    Lo,
    Lt,
    Lv,
    Mg,
    Mi,
    Mk,
    Ml,
    Mn,
    Mr,
    Ms,
    Mt,
    My,
    Ne,
    Nl,
    Nn,
    No,
    Oc,
    Or,
    Pa,
    Pl,
    Ps,
    Pt,
    Ro,
    Ru,
    Sa,
    Sd,
    Si,
    Sk,
    Sl,
    Sn,
    So,
    Sq,
    Sr,
    Su,
    Sv,
    Sw,
    Ta,
    Te,
    Tg,
    Th,
    Tk,
    Tl,
    Tr,
    Tt,
    Uk,
    Ur,
    Uz,
    Vi,
    Yi,
    Yo,
    Yue,
    Zh,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum UiLanguage {
    /// Follow the user's OS/browser language when MIA has a matching UI pack.
    #[default]
    System,
    Pt,
    En,
    Es,
    Fr,
    De,
    It,
    Ja,
    Zh,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum Engine {
    #[default]
    Cpu,
    Cuda,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum HudPosition {
    #[default]
    Caret,
    BottomCenter,
    BottomRight,
}

/// Which recording indicator(s) the engine drives during a dictation session.
/// Each surface is an independent boolean: `overlay` enables the floating mic HUD;
/// `tray` enables the badge on the tray icon. Both default to `true`.
/// Read per phase-change in `dictation.rs::show_phase`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Indicator {
    pub overlay: bool,
    pub tray: bool,
}

impl Default for Indicator {
    fn default() -> Self {
        Self { overlay: true, tray: true }
    }
}

impl Indicator {
    /// Whether the floating HUD overlay should receive `hud://state`/`hud://level`.
    pub fn shows_overlay(self) -> bool {
        self.overlay
    }
    /// Whether the tray icon should reflect the phase (badge + tooltip).
    pub fn shows_tray(self) -> bool {
        self.tray
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralSettings {
    pub launch_at_login: bool,
    /// When MIA is started by the OS at login, stay in the tray instead of opening the
    /// Hub (lib.rs `should_start_hidden`). Only meaningful while `launch_at_login` is on.
    pub start_minimized: bool,
    pub dictation_enabled: bool,
    pub ui_language: UiLanguage,
    pub default_language: DefaultLanguage,
    /// Master switch for voice-triggered snippet expansion in the pipeline (Phase 3).
    pub snippets_enabled: bool,
    /// First-run gate (onboarding.md Rule 1): once the wizard finishes, MIA boots
    /// straight to the tray instead of re-opening onboarding.
    pub onboarding_completed: bool,
    /// Play a subtle sound when dictation starts and ends (start = listening, end = inserted).
    pub dictation_sounds: bool,
    /// After pasting at the cursor, also leave the dictated text on the clipboard for a
    /// later Ctrl+V (inject.rs `set_clipboard`, applied at the end of the pipeline).
    pub copy_to_clipboard: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            launch_at_login: false,
            start_minimized: true,
            dictation_enabled: true,
            ui_language: UiLanguage::System,
            default_language: DefaultLanguage::Auto,
            snippets_enabled: true,
            onboarding_completed: false,
            dictation_sounds: true,
            copy_to_clipboard: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ModelSettings {
    pub model: String,
    pub engine: Engine,
    pub unload_on_idle: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub comparison_models: Vec<String>,
}

impl Default for ModelSettings {
    fn default() -> Self {
        Self { model: DEFAULT_MODEL_ID.to_string(), engine: Engine::Cpu, unload_on_idle: false, comparison_models: Vec::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioSettings {
    pub input_device: String,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self { input_device: DEFAULT_DEVICE.to_string() }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct CleanupSettings {
    pub filler_removal: bool,
    pub spoken_punctuation: bool,
    pub stutter_collapse: bool,
    pub capitalization: bool,
}

impl Default for CleanupSettings {
    fn default() -> Self {
        Self {
            filler_removal: true,
            spoken_punctuation: true,
            stutter_collapse: true,
            capitalization: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct HudSettings {
    pub position: HudPosition,
    /// Which recording indicator(s) to show during dictation (overlay / tray / both).
    pub indicator: Indicator,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdatesSettings {
    pub auto_check_updates: bool,
}

impl Default for UpdatesSettings {
    fn default() -> Self {
        Self { auto_check_updates: true }
    }
}

/// Per-app writing styles / context (Phase 3 — per-app-context.md). Off by default; when
/// enabled, the orchestrator matches the focused app's executable and applies any override
/// (language / injection backend / trailing period / spoken punctuation).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PerAppSettings {
    pub enabled: bool,
    pub styles: Vec<crate::app_styles::AppStyle>,
}

/// The full preferences tree (Rule 1). `schemaVersion` drives migration (Rule 6).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub general: GeneralSettings,
    #[serde(default)]
    pub hotkey: crate::hotkey::HotkeyConfig,
    #[serde(default)]
    pub model: ModelSettings,
    #[serde(default)]
    pub audio: AudioSettings,
    #[serde(default)]
    pub cleanup: CleanupSettings,
    #[serde(default)]
    pub hud: HudSettings,
    #[serde(default)]
    pub updates: UpdatesSettings,
    #[serde(default)]
    pub per_app: PerAppSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            general: GeneralSettings::default(),
            hotkey: crate::hotkey::HotkeyConfig::default(),
            model: ModelSettings::default(),
            audio: AudioSettings::default(),
            cleanup: CleanupSettings::default(),
            hud: HudSettings::default(),
            updates: UpdatesSettings::default(),
            per_app: PerAppSettings::default(),
        }
    }
}

/// A merge-patch: only present groups change (Rule 3). Group-granular (the UI sends
/// the whole group it edited) — coarser than per-field but avoids round-tripping the
/// whole tree and keeps the merge total and testable.
#[derive(Deserialize, Default, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct SettingsPatch {
    pub general: Option<GeneralSettings>,
    pub hotkey: Option<crate::hotkey::HotkeyConfig>,
    pub model: Option<ModelSettings>,
    pub audio: Option<AudioSettings>,
    pub cleanup: Option<CleanupSettings>,
    pub hud: Option<HudSettings>,
    pub updates: Option<UpdatesSettings>,
    pub per_app: Option<PerAppSettings>,
}

// ─────────────────────────────────────────────────────────────────────────────
// Pure core (cargo-tested, no I/O)
// ─────────────────────────────────────────────────────────────────────────────

/// Apply a patch to a base, then re-validate (Rule 3).
pub fn apply_patch(base: &Settings, patch: &SettingsPatch) -> Settings {
    let mut s = base.clone();
    if let Some(g) = &patch.general {
        s.general = g.clone();
    }
    if let Some(h) = &patch.hotkey {
        s.hotkey = h.clone();
    }
    if let Some(m) = &patch.model {
        s.model = m.clone();
    }
    if let Some(a) = &patch.audio {
        s.audio = a.clone();
    }
    if let Some(c) = &patch.cleanup {
        s.cleanup = *c;
    }
    if let Some(h) = &patch.hud {
        s.hud = *h;
    }
    if let Some(u) = &patch.updates {
        s.updates = *u;
    }
    if let Some(p) = &patch.per_app {
        s.per_app = p.clone();
    }
    validate(s)
}

/// Clamp / normalize defensively — the UI is never the only guard (Rule 3, §4). An
/// unparseable hotkey or empty device/model falls back to its default.
pub fn validate(mut s: Settings) -> Settings {
    s.schema_version = SCHEMA_VERSION;
    s.general.dictation_enabled = true;
    if crate::hotkey::parse_accelerator(&s.hotkey.accelerator).is_err() {
        s.hotkey.accelerator = crate::hotkey::DEFAULT_ACCEL.to_string();
    }
    if s.audio.input_device.trim().is_empty() {
        s.audio.input_device = DEFAULT_DEVICE.to_string();
    }
    if s.model.model.trim().is_empty() {
        s.model.model = DEFAULT_MODEL_ID.to_string();
    }
    let mut seen = std::collections::HashSet::new();
    s.model.comparison_models.retain(|id| {
        *id != s.model.model && crate::stt_catalog::model_def(id).is_some() && seen.insert(id.clone())
    });
    // Drop blank / duplicate per-app rules so a malformed UI write can't break matching.
    s.per_app.styles = crate::app_styles::sanitize(std::mem::take(&mut s.per_app.styles));
    s
}

/// Upgrade an older on-disk JSON shape in memory (Rule 6). For v1 this just ensures
/// `schemaVersion` is present/current; field-shape upgrades slot in here later.
fn migrate(mut value: serde_json::Value) -> serde_json::Value {
    if let Some(obj) = value.as_object_mut() {
        let ver = obj.get("schemaVersion").and_then(|v| v.as_u64()).unwrap_or(0);
        if ver < SCHEMA_VERSION as u64 {
            obj.insert("schemaVersion".to_string(), serde_json::json!(SCHEMA_VERSION));
        }
        // Migrate hud.indicator from the legacy string enum ("overlay" | "tray") to the
        // independent-boolean struct ({overlay, tray}). A string value means an old file.
        if let Some(hud) = obj.get_mut("hud").and_then(|h| h.as_object_mut()) {
            if let Some(ind) = hud.get("indicator") {
                if ind.is_string() {
                    let new_ind = match ind.as_str().unwrap_or("") {
                        "tray" => serde_json::json!({"overlay": false, "tray": true}),
                        _ => serde_json::json!({"overlay": true, "tray": false}),
                    };
                    hud.insert("indicator".to_string(), new_ind);
                }
            }
        }
    }
    value
}

/// Move a selection of a model MIA no longer offers to its successor (settings.md Rule 6).
/// Medium and Large v3 go to Turbo: same engine, languages and dictionary bias. Small goes
/// to the default, or to Turbo when a pinned language (global or per app) is one Cohere
/// cannot transcribe.
/// The successor may not be on disk yet, so onboarding reopens to offer the download;
/// the UI closes it by itself when the model is already there (onboarding.md Rule 1).
fn replace_retired_model(mut s: Settings) -> Settings {
    let successor = match s.model.model.as_str() {
        "medium" | "large-v3" => WHISPER_MODEL_ID,
        "small" if pinned_languages(&s).into_iter().all(default_model_covers) => DEFAULT_MODEL_ID,
        "small" => WHISPER_MODEL_ID,
        _ => return s,
    };
    s.model.model = successor.to_string();
    s.general.onboarding_completed = false;
    s
}

/// The global dictation language and, with per-app styles on, every one a rule forces.
fn pinned_languages(s: &Settings) -> Vec<DefaultLanguage> {
    let rules = s.per_app.styles.iter().filter(|_| s.per_app.enabled);
    std::iter::once(s.general.default_language).chain(rules.filter_map(|r| r.language)).collect()
}

fn default_model_covers(language: DefaultLanguage) -> bool {
    let Some(model) = crate::stt_catalog::model_def(DEFAULT_MODEL_ID) else {
        return false;
    };
    let code = crate::dictation::stt_lang(language);
    crate::stt_catalog::checked_language(model.family, code.as_deref()).is_ok()
}

/// Parse raw `settings.json` text → migrate → deserialize (missing groups default)
/// → validate. Pure; the loader maps an `Err` here to the corrupt-file path (Rule 5).
pub fn parse_settings(raw: &str) -> Result<Settings, String> {
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("settings parse error: {e}"))?;
    let migrated = migrate(value);
    let parsed: Settings =
        serde_json::from_value(migrated).map_err(|e| format!("settings shape error: {e}"))?;
    Ok(validate(replace_retired_model(parsed)))
}

// ─────────────────────────────────────────────────────────────────────────────
// Persistence + managed state + commands
// ─────────────────────────────────────────────────────────────────────────────

/// The in-memory authoritative copy, loaded once at startup (Rule 2).
pub struct SettingsState {
    inner: Mutex<Settings>,
    /// Whether the disk copy has been loaded into `inner` yet. The state is managed
    /// with *defaults* on the builder (so commands never crash on an early invoke),
    /// but the packaged webview can `invoke("get_settings")` BEFORE `setup` runs its
    /// hydrate — and a plain default read there makes the app think onboarding is
    /// unfinished and every preference is reset. This flag drives a one-shot
    /// lazy-load so the first reader hydrates from disk no matter who wins the race.
    hydrated: AtomicBool,
}

impl SettingsState {
    pub fn new(settings: Settings) -> Self {
        Self { inner: Mutex::new(settings), hydrated: AtomicBool::new(false) }
    }

    /// Replace the in-memory settings with the disk-loaded copy at startup. First
    /// hydrator wins: if a racing `get_settings`/`update_settings` already lazy-loaded
    /// the same disk file, this is a no-op so `setup` can't clobber a fresher value.
    pub fn hydrate(&self, settings: Settings) {
        if self.hydrated.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Ok(mut guard) = self.inner.lock() {
            *guard = settings;
        }
    }

    /// Read the settings, lazy-loading from disk on the first access if `setup`'s
    /// hydrate has not run yet (the packaged webview can invoke before it). Without
    /// this, an early read returns defaults — re-running onboarding and "resetting"
    /// every saved preference until the next write (settings.md Rule 2).
    fn get_or_hydrate(&self, app: &AppHandle) -> Result<Settings, String> {
        if !self.hydrated.load(Ordering::Acquire) {
            let loaded = load_settings(app);
            // Claim the hydration; only the winner writes the disk copy in.
            if !self.hydrated.swap(true, Ordering::AcqRel) {
                *self.inner.lock().map_err(|_| "settings state poisoned".to_string())? =
                    loaded.clone();
                return Ok(loaded);
            }
        }
        self.get()
    }

    fn get(&self) -> Result<Settings, String> {
        Ok(self.inner.lock().map_err(|_| "settings state poisoned".to_string())?.clone())
    }

    /// In-process snapshot for the orchestrator (dictation.rs).
    pub fn snapshot(&self) -> Result<Settings, String> {
        self.get()
    }

    fn set(&self, settings: Settings) -> Result<(), String> {
        *self.inner.lock().map_err(|_| "settings state poisoned".to_string())? = settings;
        Ok(())
    }
}

fn settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_config_dir().map_err(|e| e.to_string())?.join("settings.json"))
}

/// Translate a raw write error into the user-presentable wording the spec locks in
/// (settings.md §error map): a read-only/locked file gets a specific message; anything
/// else is wrapped. `atomic_write_json` flattens the `io::Error` to a string, so we
/// detect the permission case by its OS phrasing ("denied" / "permission").
fn map_write_err(raw: String) -> String {
    let lower = raw.to_lowercase();
    if lower.contains("denied") || lower.contains("permission") {
        "settings file is read-only or locked".to_string()
    } else {
        format!("could not write settings: {raw}")
    }
}

/// Move an unparseable file aside so the app starts clean on defaults (Rule 5).
fn sideline_corrupt(path: &Path) {
    let ts = crate::persist::now_secs();
    let backup = path.with_file_name(format!("settings.corrupt-{ts}.json"));
    let _ = std::fs::rename(path, backup);
}

/// Failure-safe load (Rule 4/5): missing → defaults; corrupt → defaults + backup.
/// WHY this does NOT use `persist::load_json_or_default`: the primary config must not
/// silently vanish on a parse error — a corrupt `settings.json` is sidelined to a
/// timestamped backup (recoverable) rather than discarded like the secondary stores.
pub fn load_settings(app: &AppHandle) -> Settings {
    let Ok(path) = settings_path(app) else {
        return Settings::default();
    };
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Settings::default(); // missing file is first-run, not an error
    };
    match parse_settings(&raw) {
        Ok(settings) => settings,
        Err(_) => {
            sideline_corrupt(&path);
            Settings::default()
        }
    }
}

/// Atomic write via the shared helper, mapping its error to the spec's locked wording.
fn save_settings(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let path = settings_path(app)?;
    crate::persist::atomic_write_json(&path, settings).map_err(map_write_err)
}

/// Return the in-memory settings, lazy-loading from disk if the early webview beat
/// `setup`'s hydrate (Rule 2) — otherwise onboarding re-runs and prefs look reset.
#[tauri::command]
pub fn get_settings(
    app: AppHandle,
    state: State<'_, SettingsState>,
) -> Result<Settings, String> {
    state.get_or_hydrate(&app)
}

/// Merge a patch, validate, persist atomically, update the in-memory copy, and apply
/// the runtime side effects of changed groups (§2): re-register the PTT hotkey and
/// invalidate the warm engine on a model change. (launch-at-login lands in Phase 4.)
#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, SettingsState>,
    hotkey: State<'_, crate::hotkey::HotkeyRuntime>,
    stt: State<'_, crate::stt::SttState>,
    patch: SettingsPatch,
) -> Result<Settings, String> {
    // Lazy-hydrate first: an early write before `setup`'s hydrate would otherwise read
    // defaults as `current` and persist defaults-plus-this-field, wiping the disk file.
    let current = state.get_or_hydrate(&app)?;
    let next = apply_patch(&current, &patch);
    // Probe/apply the PTT hotkey before persisting so a conflicting chord is rejected
    // and the old binding/config stays (Rule 8). If the disk write fails below, roll
    // back the runtime binding to the previous config.
    if next.hotkey != current.hotkey {
        crate::hotkey::register_hotkey_runtime(&app, &hotkey, next.hotkey.clone())?;
    }
    if let Err(e) = save_settings(&app, &next) {
        if next.hotkey != current.hotkey {
            let _ = crate::hotkey::register_hotkey_runtime(&app, &hotkey, current.hotkey.clone());
        }
        return Err(e);
    }
    state.set(next.clone())?;
    // Side effect: any model-setting change invalidates the warm engine after the
    // new setting is durable, then warms the chosen model off the IPC path.
    if next.model.model != current.model.model || next.model.engine != current.model.engine
        || next.model.unload_on_idle != current.model.unload_on_idle
    {
        let _ = crate::stt::unload(&stt);
        crate::stt::warm_model_in_background(app.clone(), next.model.model.clone());
    }
    if next.model.comparison_models != current.model.comparison_models {
        stt.retain_comparisons(&next.model.comparison_models);
    }
    // Side effect: keep the OS autostart entry in sync with the toggle (best-effort).
    if next.general.launch_at_login != current.general.launch_at_login {
        use tauri_plugin_autostart::ManagerExt;
        let mgr = app.autolaunch();
        let _ = if next.general.launch_at_login { mgr.enable() } else { mgr.disable() };
    }
    if next.general.ui_language != current.general.ui_language {
        crate::tray::refresh_labels(&app);
    }
    Ok(next)
}

/// Overwrite with defaults; persist; update the in-memory copy ("Reset to defaults").
#[tauri::command]
pub fn reset_settings(
    app: AppHandle,
    state: State<'_, SettingsState>,
) -> Result<Settings, String> {
    let next = Settings::default();
    save_settings(&app, &next)?;
    state.set(next.clone())?;
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_spec() {
        let s = Settings::default();
        assert_eq!(s.schema_version, SCHEMA_VERSION);
        assert_eq!(s.general.ui_language, UiLanguage::System);
        assert_eq!(s.general.default_language, DefaultLanguage::Auto);
        assert!(s.general.dictation_enabled);
        assert!(!s.general.launch_at_login);
        assert_eq!(s.hotkey.accelerator, crate::hotkey::DEFAULT_ACCEL);
        assert_eq!(s.model.model, DEFAULT_MODEL_ID);
        assert_eq!(s.model.engine, Engine::Cpu);
        assert!(!s.model.unload_on_idle);
        assert_eq!(s.audio.input_device, "default");
        assert!(s.cleanup.filler_removal && s.cleanup.capitalization);
        assert_eq!(s.hud.position, HudPosition::Caret);
        // Default indicator shows both surfaces.
        assert!(s.hud.indicator.overlay && s.hud.indicator.tray);
        assert!(s.updates.auto_check_updates);
        assert!(!s.per_app.enabled);
        assert!(s.per_app.styles.is_empty());
    }

    #[test]
    fn indicator_dispatch_flags() {
        // A swapped field here would silently route phase events to the wrong surface.
        let overlay_only = Indicator { overlay: true, tray: false };
        assert!(overlay_only.shows_overlay() && !overlay_only.shows_tray());
        let tray_only = Indicator { overlay: false, tray: true };
        assert!(tray_only.shows_tray() && !tray_only.shows_overlay());
        let both = Indicator::default();
        assert!(both.shows_overlay() && both.shows_tray());
    }

    #[test]
    fn validate_sanitizes_per_app_styles() {
        use crate::app_styles::AppStyle;
        let mut s = Settings::default();
        s.per_app.styles = vec![
            AppStyle { match_exe: "  code  ".to_string(), ..Default::default() },
            AppStyle { match_exe: "code".to_string(), ..Default::default() }, // dup
            AppStyle { match_exe: "".to_string(), ..Default::default() },      // blank
        ];
        let v = validate(s);
        assert_eq!(v.per_app.styles.len(), 1);
        assert_eq!(v.per_app.styles[0].match_exe, "code"); // trimmed
    }

    #[test]
    fn apply_patch_merges_only_present_groups() {
        let base = Settings::default();
        let patch = SettingsPatch {
            general: Some(GeneralSettings { launch_at_login: true, ..Default::default() }),
            ..Default::default()
        };
        let next = apply_patch(&base, &patch);
        assert!(next.general.launch_at_login); // changed
        assert_eq!(next.model, base.model); // untouched
        assert_eq!(next.audio, base.audio); // untouched
    }

    #[test]
    fn validate_resets_bad_accelerator_and_empty_device() {
        let mut s = Settings::default();
        s.hotkey.accelerator = "not a chord %%%".to_string();
        s.audio.input_device = "   ".to_string();
        s.model.model = "".to_string();
        let v = validate(s);
        assert_eq!(v.hotkey.accelerator, crate::hotkey::DEFAULT_ACCEL);
        assert_eq!(v.audio.input_device, "default");
        assert_eq!(v.model.model, DEFAULT_MODEL_ID);
    }

    #[test]
    fn default_model_is_the_recommended_one() {
        let model = crate::stt_catalog::model_def(DEFAULT_MODEL_ID).unwrap();
        assert!(crate::stt_catalog::is_offered(model));
        assert_eq!(model.recommended, crate::crispasr::SUPPORTED);
        assert!(crate::stt_catalog::model_def(WHISPER_MODEL_ID).is_some());
    }

    fn parsed_with(model: &str, language: &str) -> Settings {
        let raw = serde_json::json!({
            "general": { "defaultLanguage": language, "onboardingCompleted": true },
            "model": { "model": model },
        });
        parse_settings(&raw.to_string()).unwrap()
    }

    #[test]
    fn retired_models_move_to_their_successor_and_reopen_onboarding() {
        for (old, new) in [
            ("small", DEFAULT_MODEL_ID),
            ("medium", WHISPER_MODEL_ID),
            ("large-v3", WHISPER_MODEL_ID),
        ] {
            let s = parsed_with(old, "pt");
            assert_eq!(s.model.model, new, "{old}");
            assert!(!s.general.onboarding_completed, "{old}");
        }
    }

    #[test]
    fn small_moves_to_whisper_for_a_language_cohere_lacks() {
        assert_eq!(parsed_with("small", "ru").model.model, WHISPER_MODEL_ID);
        assert_eq!(parsed_with("small", "auto").model.model, DEFAULT_MODEL_ID);
    }

    #[test]
    fn a_per_app_language_cohere_lacks_also_sends_small_to_whisper() {
        use crate::app_styles::AppStyle;
        let mut s = Settings::default();
        s.model.model = "small".to_string();
        let rule = AppStyle {
            match_exe: "telegram".to_string(),
            language: Some(DefaultLanguage::Ru),
            ..Default::default()
        };
        s.per_app.styles = vec![rule];
        assert_eq!(replace_retired_model(s.clone()).model.model, DEFAULT_MODEL_ID); // rules off
        s.per_app.enabled = true;
        assert_eq!(replace_retired_model(s).model.model, WHISPER_MODEL_ID);
    }

    #[test]
    fn kept_models_are_left_alone() {
        for model in crate::stt_catalog::MODELS {
            let s = parsed_with(model.id, "pt");
            assert_eq!(s.model.model, model.id);
            assert!(s.general.onboarding_completed, "{}", model.id);
        }
    }

    #[test]
    fn migrate_inserts_missing_schema_version() {
        let v = serde_json::json!({ "general": {} });
        let migrated = migrate(v);
        assert_eq!(migrated.get("schemaVersion").and_then(|x| x.as_u64()), Some(SCHEMA_VERSION as u64));
    }

    #[test]
    fn parse_round_trips_default() {
        let json = serde_json::to_string(&Settings::default()).unwrap();
        assert_eq!(parse_settings(&json).unwrap(), Settings::default());
    }

    #[test]
    fn parse_fills_missing_groups_with_defaults() {
        // A partial file (only schemaVersion) must load, not fail (Rule 6 tolerance).
        let s = parse_settings(r#"{ "schemaVersion": 1 }"#).unwrap();
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn parse_tolerates_missing_schema_version() {
        let s = parse_settings(r#"{ "general": {} }"#).unwrap();
        assert_eq!(s.schema_version, SCHEMA_VERSION);
    }

    #[test]
    fn parse_rejects_garbage() {
        assert!(parse_settings("}{ not json").is_err());
    }

    #[test]
    fn hydrate_is_first_writer_wins() {
        // Regression: the packaged webview can `get_settings` before `setup` hydrates.
        // The lazy path loads disk and claims hydration; a later `setup` hydrate must
        // then be a no-op so it can't reset onboarding/prefs back to the older snapshot.
        let state = SettingsState::new(Settings::default());
        let mut loaded = Settings::default();
        loaded.general.onboarding_completed = true;
        state.hydrate(loaded); // first hydrator (stands in for the lazy-load winner)
        assert!(state.get().unwrap().general.onboarding_completed);
        state.hydrate(Settings::default()); // second (setup) — onboarding_completed = false
        assert!(
            state.get().unwrap().general.onboarding_completed,
            "a second hydrate must not clobber the value the first hydrator installed",
        );
    }

    #[test]
    fn map_write_err_flags_permission_and_wraps_the_rest() {
        // The spec locks this exact wording for a denied/locked file (settings.md error map).
        assert_eq!(map_write_err("Access is denied. (os error 5)".into()), "settings file is read-only or locked");
        assert_eq!(map_write_err("permission denied".into()), "settings file is read-only or locked");
        // Anything else is wrapped verbatim so the cause survives to the UI.
        assert_eq!(map_write_err("No space left on device".into()), "could not write settings: No space left on device");
    }
}
