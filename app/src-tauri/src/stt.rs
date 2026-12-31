//! Speech-to-text engine — a **warm/resident** model, by default on a `whisper-server` sidecar (ADR-004
//! MVP default; cmake-free, reuses Toolzy's binary-fetch + download machinery).
//! The model loads once when the server starts; each utterance is a localhost
//! POST of in-memory PCM (never disk, ADR-001). `whisper-rs` in-process is the
//! later optimization behind the same `SttBackend` seam.
//!
//! The registry / download / GPU-engine code follows the proven file-transcription
//! pattern documented in `docs/specs/speech-to-text.md`, adapted to MIA's warm live path.
//!
//! Cohere Transcribe 2 models (ADR-012) run on a second warm sidecar, CrispASR
//! (`crispasr.rs`), and TinyASR (ADR-013) runs inside MIA itself (`tinyasr_engine.rs`).
//! The model registry lives in `stt_catalog.rs`, the files on disk in `model_files.rs`.
//! All engines share the download and warm-lifecycle machinery below.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use crate::crispasr;
use crate::model_files::{self, file_matches_size, remove_invalid_file, verify_file_sha256};
use crate::stt_catalog::{self, ModelDef, ModelFamily, ModelFile};
use crate::{tinyasr_engine, tinyasr_packs};

/// Silero VAD model — passed to the warm engine (`server_args` / `crispasr::server_args` → `--vad-model`) for
/// server-side silence gating / anti-hallucination, NOT to `vad.rs` (which is a pure
/// probability-fed state machine that loads no model). Same `.bin` Toolzy fetches.
const VAD_FILENAME: &str = "ggml-silero-v6.2.0.bin";
const VAD_URL: &str =
    "https://huggingface.co/ggml-org/whisper-vad/resolve/main/ggml-silero-v6.2.0.bin";
const VAD_SHA256: &str = "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987";
const VAD_SIZE_BYTES: u64 = 885_098;
/// Self-contained NVIDIA (CUDA) whisper.cpp build — bundles cuBLAS DLLs, needs only
/// an NVIDIA driver. Downloaded on demand (~435 MB) for the GPU speedup.
const GPU_URL: &str =
    "https://github.com/ggml-org/whisper.cpp/releases/download/v1.8.4/whisper-cublas-12.4.0-bin-x64.zip";
const GPU_SHA256: &str = "b07cff4e59831b227896018facbb6334907bf324a342c84597c44f087823d252";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperModel {
    id: String,
    label: String,
    size_mb: u32,
    downloaded: bool,
    recommended: bool,
    /// Which engine runs it (`whisper` | `cohere` | `tinyAsr`).
    engine: ModelFamily,
    languages: &'static [&'static str],
    /// Language → additional MiB needed beyond the base model.
    missing_packs: std::collections::BTreeMap<&'static str, u64>,
    /// Whether the dictionary bias reaches recognition (Whisper and TinyASR).
    supports_bias: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuStatus {
    gpu_present: bool,
    downloaded: bool,
    /// The CrispASR CUDA build (Cohere GPU engine) is installed.
    cohere_downloaded: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WarmStatus {
    loaded: bool,
    model: Option<String>,
    warming: bool,
    target_model: Option<String>,
    backend: String,
    gpu: bool,
}

/// One-time model download progress, streamed to the UI over a Tauri `Channel`.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    percent: f64,
    downloaded: u64,
    total: Option<u64>,
}

/// The resident engine + which model it has loaded.
struct WarmEngine {
    model: String,
    gpu: bool,
    /// Which engine this is — picks request fields and parser.
    family: ModelFamily,
    runtime: Runtime,
}

/// Where the warm model lives.
enum Runtime {
    /// A localhost server process (whisper-server or CrispASR).
    Sidecar(Sidecar),
    /// MIA's own memory (TinyASR). Shared so that a transcription runs without the
    /// state lock, which `warm_status` takes on the UI thread.
    InProcess(Arc<tinyasr_engine::Engine>),
}

struct Sidecar {
    child: Child,
    port: u16,
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What one transcription needs from the warm engine, taken out from under the lock.
enum Target {
    Port(u16),
    InProcess(Arc<tinyasr_engine::Engine>),
}

impl Runtime {
    fn target(&self) -> Target {
        match self {
            Runtime::Sidecar(sidecar) => Target::Port(sidecar.port),
            Runtime::InProcess(engine) => Target::InProcess(Arc::clone(engine)),
        }
    }
}

/// Managed Tauri state: the warm engine (loaded once, shared across utterances).
#[derive(Default)]
pub struct SttState {
    engine: Mutex<Option<WarmEngine>>,
    loading: Mutex<()>,
    warm_target: Mutex<Option<String>>,
    downloads: Mutex<HashMap<String, Arc<AtomicBool>>>,
    // Secondary slots never acquire children. Only the managed root owns this cache.
    comparisons: Mutex<HashMap<String, Arc<SttState>>>,
}

impl SttState {
    pub fn comparison(&self, id: &str) -> Result<Arc<SttState>, String> {
        let mut slots = self.comparisons.lock().map_err(|_| "comparison lock poisoned")?;
        Ok(slots.entry(id.to_owned()).or_default().clone())
    }

    pub fn retain_comparisons(&self, selected: &[String]) {
        if let Ok(mut slots) = self.comparisons.lock() {
            slots.retain(|id, _| selected.contains(id));
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Pure helpers (cargo-tested)
// ─────────────────────────────────────────────────────────────────────────────

/// Encode mono/stereo 16-bit PCM as a canonical 44-byte-header WAV (what Whisper
/// wants). Kept in memory — the buffer never touches disk (ADR-001).
fn wav_from_pcm16(samples: &[i16], sample_rate: u32, channels: u16) -> Vec<u8> {
    let bits: u16 = 16;
    let byte_rate = sample_rate * channels as u32 * (bits / 8) as u32;
    let block_align = channels * (bits / 8);
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVE");
    v.extend_from_slice(b"fmt ");
    v.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    v.extend_from_slice(&1u16.to_le_bytes()); // audio format = PCM
    v.extend_from_slice(&channels.to_le_bytes());
    v.extend_from_slice(&sample_rate.to_le_bytes());
    v.extend_from_slice(&byte_rate.to_le_bytes());
    v.extend_from_slice(&block_align.to_le_bytes());
    v.extend_from_slice(&bits.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}

/// Build a `multipart/form-data` body: the WAV file part + simple string fields.
/// Pure → unit-tested. The caller sets `Content-Type: multipart/form-data; boundary=<b>`.
fn multipart_body(boundary: &str, wav: &[u8], fields: &[(&str, &str)]) -> Vec<u8> {
    let mut b = Vec::new();
    for (k, v) in fields {
        b.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        b.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{k}\"\r\n\r\n").as_bytes(),
        );
        b.extend_from_slice(v.as_bytes());
        b.extend_from_slice(b"\r\n");
    }
    b.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    b.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\n",
    );
    b.extend_from_slice(b"Content-Type: audio/wav\r\n\r\n");
    b.extend_from_slice(wav);
    b.extend_from_slice(b"\r\n");
    b.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    b
}

/// whisper-server `/inference` URL for a port.
fn inference_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/inference")
}

/// whisper-server startup args. Anti-hallucination is applied **per request**:
/// `temperature_inc=0` disables whisper's temperature fallback ladder (= whisper-cli
/// `--no-fallback`), and each `/inference` is an independent, stateless call so no
/// prior transcript conditions the next one (= whisper-cli `--max-context 0`). Those
/// literal CLI flags are not whisper-server flags and aren't needed here (ADR-007).
fn server_args(model: &Path, vad_model: &Path, port: u16, threads: usize) -> Vec<String> {
    vec![
        "-m".into(),
        model.to_string_lossy().into_owned(),
        "--host".into(),
        "127.0.0.1".into(),
        "--port".into(),
        port.to_string(),
        "-t".into(),
        threads.to_string(),
        // Server-side Silero VAD (whisper.cpp built-in): only detected speech reaches
        // Whisper, so silence / non-speech can't become hallucinated text — the warm,
        // resident equivalent of the planned per-frame VAD gate (ADR-007).
        "--vad".into(),
        "--vad-model".into(),
        vad_model.to_string_lossy().into_owned(),
        // whisper.cpp's VAD defaults (min-silence 100 ms, pad 30 ms) cut segments on
        // tiny intra-word energy dips, then splice the halves back together — Whisper
        // then decodes the word split in two ("agu enta", "cons enso"). Match
        // faster-whisper's battle-tested values: only a ≥2 s pause splits a segment,
        // and each segment keeps 400 ms of context on both edges. Long leading/
        // trailing silence is still trimmed, so the anti-hallucination gate holds.
        "--vad-min-silence-duration-ms".into(),
        "2000".into(),
        "--vad-speech-pad-ms".into(),
        "400".into(),
    ]
}

/// Per-request `/inference` fields enforcing deterministic, faithful decoding.
/// `prompt` is the custom-dictionary bias text (Whisper's initial prompt) — a
/// comma-joined term list that nudges spelling of names/jargon (custom-dictionary.md).
///
/// `language` None asks the engine to detect it. That has to be said: without the field
/// whisper-server decodes as English, and speech in another language comes out translated.
/// The detected language is only named in the `verbose_json` reply.
fn inference_fields(language: Option<&str>, prompt: Option<&str>) -> Vec<(String, String)> {
    let mut f = vec![
        ("temperature".into(), "0.0".into()),
        // temperature_inc=0 disables whisper's temperature fallback ladder (the
        // whisper-server equivalent of whisper-cli's `--no-fallback`).
        ("temperature_inc".into(), "0.0".into()),
        ("language".into(), language.unwrap_or("auto").to_string()),
    ];
    if language.is_some() {
        f.push(("response_format".into(), "json".into()));
    } else {
        f.push(("response_format".into(), "verbose_json".into()));
        // The probabilities would cost one more pass over the audio, and nothing reads them.
        f.push(("no_language_probabilities".into(), "true".into()));
    }
    if let Some(p) = prompt.map(str::trim).filter(|p| !p.is_empty()) {
        f.push(("prompt".into(), p.to_string()));
    }
    f
}

/// Per-request `/inference` fields for the engine that serves `family`.
fn request_fields(
    family: ModelFamily,
    language: Option<&str>,
    prompt: Option<&str>,
) -> Vec<(String, String)> {
    match family {
        ModelFamily::Whisper => inference_fields(language, prompt),
        ModelFamily::Cohere => crispasr::inference_fields(language),
        // In process: there is no request to build.
        ModelFamily::TinyAsr => Vec::new(),
    }
}

/// What the engine heard: the raw text and, when it was asked to detect the language,
/// the name it gave it ("portuguese"; see `cleanup::lang_from_code`).
#[derive(Debug, PartialEq, Eq)]
pub struct Transcript {
    pub text: String,
    pub language: Option<String>,
}

/// Extract the transcript from a whisper-server JSON reply (`{"text": "..."}`, plus
/// `"language"` in `verbose_json`); falls back to the raw body if it isn't the expected
/// JSON.
///
/// whisper-server terminates every internal decode segment with `\n`, and a
/// segment boundary can fall mid-word ("ao cons\nenso…"). Whisper's tokens keep
/// word spacing themselves — a continuation segment starts without a leading
/// space, a new-word segment starts with one — so *deleting* the newlines (not
/// turning them into spaces) reconstructs the exact text ("consenso").
fn parse_inference(body: &str) -> Transcript {
    let reply = serde_json::from_str::<serde_json::Value>(body).ok();
    let field = |name: &str| reply.as_ref()?.get(name)?.as_str().map(str::to_string);
    let text = if reply.is_some() { field("text").unwrap_or_default() } else { body.to_string() };
    Transcript {
        text: text.replace(['\r', '\n'], "").trim().to_string(),
        language: field("language"),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Filesystem / model management (reused from Toolzy)
// ─────────────────────────────────────────────────────────────────────────────

fn models_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("models"))
}

/// Registry entry for a model this OS offers; anything else is refused up front, so a
/// stale setting can never fetch or start an engine build made for another OS.
fn offered_def(model: &str) -> Result<&'static ModelDef, String> {
    let def = stt_catalog::model_def(model).ok_or_else(|| format!("unknown model: {model}"))?;
    if stt_catalog::is_offered(def) {
        Ok(def)
    } else {
        Err(format!("model not available on this system: {model}"))
    }
}

/// The models folder, once every file of the model is there.
fn require_model(app: &AppHandle, def: &ModelDef) -> Result<PathBuf, String> {
    let dir = models_dir(app)?;
    // The download path verifies SHA-256 before publishing each final file. The warm
    // path must start immediately at app startup, so avoid hashing multi-GB models here.
    if model_files::all_installed(&dir, def.files) {
        Ok(dir)
    } else {
        Err(format!("model not downloaded: {}", def.id))
    }
}

fn require_vad(app: &AppHandle) -> Result<PathBuf, String> {
    let path = models_dir(app)?.join(VAD_FILENAME);
    if path.exists() {
        verify_file_sha256(&path, VAD_SHA256)?;
        Ok(path)
    } else {
        Err("model not downloaded: silero VAD".into())
    }
}

/// Only a Cohere model needs an engine fetched on demand (a CrispASR build).
fn engine_installed_for(family: ModelFamily, crisp_ready: bool) -> bool {
    family != ModelFamily::Cohere || crisp_ready
}

/// A model is usable when all its files have the expected size, so does the ggml Silero
/// VAD where its engine reads it, and a Cohere model has a CrispASR build (`crisp_ready`).
fn valid_downloaded_model(dir: &Path, id: &str, crisp_ready: bool) -> bool {
    let Some(model) = stt_catalog::model_def(id) else {
        return false;
    };
    let vad_ok = !stt_catalog::needs_ggml_vad(model.family)
        || file_matches_size(&dir.join(VAD_FILENAME), VAD_SIZE_BYTES);
    engine_installed_for(model.family, crisp_ready)
        && vad_ok
        && model_files::all_installed(dir, model.files)
}

fn download_progress(downloaded: u64, total: Option<u64>) -> DownloadProgress {
    let percent = match total {
        Some(t) if t > 0 => downloaded as f64 / t as f64 * 100.0,
        _ => 0.0,
    };
    DownloadProgress { percent, downloaded, total }
}

/// Progress of one file within a model's whole download, so that a model made of several
/// files fills one bar once instead of one bar per file.
fn model_progress(before: u64, in_file: u64, whole: u64) -> DownloadProgress {
    download_progress((before + in_file).min(whole), Some(whole))
}

/// Stream a URL to `dest` via a `.part` file renamed on completion, so an
/// interrupted download leaves no half file. Blocking — run off the async runtime.
/// (Lifted from Toolzy's `transcription.rs`, ureq 3.)
///
/// Integrity: every download is verified against a pinned SHA-256 on the `.part`
/// file before the final rename (speech-to-text.md Rule 11), so a tampered or
/// truncated file is never published.
fn download_file(
    url: &str,
    dest: &Path,
    report: &dyn Fn(u64, Option<u64>),
    expected_sha256: &str,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    let resp = ureq::get(url).call().map_err(|e| format!("download failed: {e}"))?;
    let total: Option<u64> = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse().ok());

    let part = dest.with_extension("part");
    let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut reader = resp.into_body().into_reader();
    let mut buf = [0u8; 65536];
    let mut downloaded = 0u64;

    loop {
        if cancelled.load(Ordering::Relaxed) {
            let _ = std::fs::remove_file(&part);
            return Err("download cancelled".into());
        }
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        if cancelled.load(Ordering::Relaxed) {
            let _ = std::fs::remove_file(&part);
            return Err("download cancelled".into());
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        downloaded += n as u64;
        report(downloaded, total);
    }

    drop(file);
    if cancelled.load(Ordering::Relaxed) {
        let _ = std::fs::remove_file(&part);
        return Err("download cancelled".into());
    }
    // A mismatched file is never kept: the next attempt starts clean instead of leaving
    // a multi-GB unverified `.part` behind.
    if let Err(e) = verify_file_sha256(&part, expected_sha256) {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    std::fs::rename(&part, dest).map_err(|e| e.to_string())
}

/// List the offered models, flagging which are installed (drives the picker + gate).
#[tauri::command]
pub fn list_whisper_models(app: AppHandle) -> Result<Vec<WhisperModel>, String> {
    let dir = models_dir(&app)?;
    let crisp_ready = crisp_exe(&app).is_ok();
    Ok(stt_catalog::offered_models()
        .map(|m| model_entry(m, &dir, crisp_ready))
        .collect())
}

/// One picker row: registry data + install state + what the model supports.
fn model_entry(m: &ModelDef, dir: &Path, crisp_ready: bool) -> WhisperModel {
    WhisperModel {
        id: m.id.into(),
        label: m.label.into(),
        size_mb: m.size_mb,
        downloaded: valid_downloaded_model(dir, m.id, crisp_ready),
        recommended: m.recommended,
        engine: m.family,
        languages: stt_catalog::supported_languages(m.family),
        missing_packs: if m.family == ModelFamily::TinyAsr {
            tinyasr_packs::missing(dir)
        } else {
            Default::default()
        },
        supports_bias: stt_catalog::supports_bias_prompt(m.family),
    }
}

/// Download a model (and the small Silero VAD model once) to app-data, streaming
/// progress. Reuses an installed model. Returns the model path.
#[tauri::command]
pub async fn download_whisper_model(
    app: AppHandle,
    stt: State<'_, SttState>,
    settings: State<'_, crate::settings::SettingsState>,
    model: String,
    language: Option<String>,
    on_progress: Channel<DownloadProgress>,
) -> Result<String, String> {
    let def = offered_def(&model)?;
    let dir = models_dir(&app)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let extra = language
        .as_deref()
        .filter(|_| def.family == ModelFamily::TinyAsr)
        .and_then(tinyasr_packs::optional);
    let already_installed = model_files::all_installed(&dir, def.files);
    let dest_str = dir.join(def.files[0].file).to_string_lossy().into_owned();
    let engine_dirs =
        if def.family == ModelFamily::Cohere { Some(crisp_dirs(&app)?) } else { None };
    let cancelled = {
        let mut downloads =
            stt.downloads.lock().map_err(|_| "stt download state poisoned".to_string())?;
        if downloads.contains_key(&model) {
            return Err(format!("download already running: {model}"));
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        downloads.insert(model.clone(), cancelled.clone());
        cancelled
    };
    let cleanup_model = model.clone();
    let task_cancelled = cancelled.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let fetched =
            fetch_model_files(def, extra, &dir, engine_dirs, &on_progress, &task_cancelled);
        if !already_installed {
            discard_if_cancelled(def, &dir, &task_cancelled);
        }
        fetched
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);

    if let Ok(mut downloads) = stt.downloads.lock() {
        downloads.remove(&cleanup_model);
    }

    result?;

    if settings.snapshot()?.model.model == model {
        warm_model_in_background(app.clone(), model);
    }

    Ok(dest_str)
}

/// A cancelled model made of several files would leave the finished ones on disk, with no
/// way to delete them: the row only offers Delete once every file is there. A failed
/// download keeps them, so a retry fetches only what is missing.
fn discard_if_cancelled(def: &ModelDef, dir: &Path, cancelled: &AtomicBool) {
    if def.files.len() < 2 || !cancelled.load(Ordering::Relaxed) {
        return;
    }
    if let Err(e) = model_files::delete(dir, def.files) {
        crate::dlog!("[stt] cancelled download left files behind: {e}");
    }
}

/// Blocking body of `download_whisper_model`: the ggml Silero VAD once (sidecar engines),
/// a CrispASR build for a Cohere model (unless one is installed), then the model's files.
fn fetch_model_files(
    def: &ModelDef,
    extra: Option<&ModelFile>,
    dir: &Path,
    engine_dirs: Option<(PathBuf, PathBuf)>,
    progress: &Channel<DownloadProgress>,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    let vad_path = dir.join(VAD_FILENAME);
    if stt_catalog::needs_ggml_vad(def.family) && !remove_invalid_file(&vad_path, VAD_SHA256)? {
        download_file(VAD_URL, &vad_path, &|_, _| {}, VAD_SHA256, cancelled)?;
    }
    if let Some((cpu_dir, cuda_dir)) = engine_dirs {
        ensure_crisp_engine(&cpu_dir, &cuda_dir, cancelled)?;
    }
    let base = (!model_files::all_installed(dir, def.files) || extra.is_none()).then_some(def);
    let whole =
        base.map_or(0, ModelDef::download_bytes) + extra.map_or(0, ModelFile::download_bytes);
    let mut before = 0;
    for file in base.into_iter().flat_map(|m| m.files).chain(extra) {
        let report = |in_file, _| {
            let _ = progress.send(model_progress(before, in_file, whole));
        };
        install_model_file(dir, file, &report, cancelled)?;
        before += file.download_bytes();
    }
    Ok(())
}

/// Fetch one file of a model unless it is already there and intact; a gzipped one is
/// verified as downloaded and again once unpacked.
fn install_model_file(
    dir: &Path,
    file: &ModelFile,
    report: &dyn Fn(u64, Option<u64>),
    cancelled: &AtomicBool,
) -> Result<(), String> {
    let dest = dir.join(file.file);
    if remove_invalid_file(&dest, file.sha256)? {
        return Ok(());
    }
    let Some(gz) = &file.gzip else {
        return download_file(file.url, &dest, report, file.sha256, cancelled);
    };
    let archive = model_files::archive_path(&dest);
    if !remove_invalid_file(&archive, gz.sha256)? {
        download_file(file.url, &archive, report, gz.sha256, cancelled)?;
    }
    model_files::unpack_gzip(&archive, &dest, file)
}

#[tauri::command]
pub fn cancel_whisper_model_download(
    stt: State<'_, SttState>,
    model: String,
) -> Result<(), String> {
    let downloads = stt
        .downloads
        .lock()
        .map_err(|_| "stt download state poisoned".to_string())?;
    let Some(cancelled) = downloads.get(&model) else {
        return Ok(());
    };
    cancelled.store(true, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub fn delete_whisper_model(
    app: AppHandle,
    stt: State<'_, SttState>,
    model: String,
) -> Result<(), String> {
    let def = stt_catalog::model_def(&model).ok_or_else(|| format!("unknown model: {model}"))?;
    {
        let downloads =
            stt.downloads.lock().map_err(|_| "stt download state poisoned".to_string())?;
        if downloads.contains_key(&model) {
            return Err(format!("download in progress: {model}"));
        }
    }

    {
        let mut engine = stt.engine.lock().map_err(|_| "stt state poisoned".to_string())?;
        if engine.as_ref().is_some_and(|warm| warm.model == model) {
            *engine = None;
        }
    }

    if let Ok(mut slots) = stt.comparisons.lock() {
        slots.remove(&model);
    }
    let dir = models_dir(&app)?;
    if def.family == ModelFamily::TinyAsr {
        tinyasr_packs::delete(&dir)?;
    }
    model_files::delete(&dir, def.files)
}

// ─────────────────────────────────────────────────────────────────────────────
// GPU engine (optional, NVIDIA) — reused from Toolzy
// ─────────────────────────────────────────────────────────────────────────────

fn gpu_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("engine-cuda"))
}

/// True when an NVIDIA driver is present (nvcuda.dll) — the GPU engine only helps then.
fn nvidia_present() -> bool {
    #[cfg(windows)]
    {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        Path::new(&root).join("System32").join("nvcuda.dll").exists()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(hit) = find_file(&p, name) {
                return Some(hit);
            }
        } else if p.file_name().and_then(|n| n.to_str()) == Some(name) {
            return Some(p);
        }
    }
    None
}

fn extract_zip(zip: &Path, tmp: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(tmp);
    std::fs::create_dir_all(tmp).map_err(|e| e.to_string())?;
    let ok = std::process::Command::new("tar")
        .args(["-xf", &zip.to_string_lossy(), "-C", &tmp.to_string_lossy()])
        .status()
        .map_err(|e| format!("extract failed: {e}"))?
        .success();
    if ok {
        Ok(())
    } else {
        Err("extract failed".into())
    }
}

/// True for a shared library an engine executable links against (Windows or macOS).
fn is_shared_library(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".dll") || name.ends_with(".dylib")
}

/// Copy an engine build's executable + sibling libraries (found by locating `exe_name`)
/// into `dest`. Libraries first, the executable last: an interrupted copy never leaves
/// an executable that looks installed without its libraries.
fn copy_engine_files(extracted: &Path, dest: &Path, exe_name: &str) -> Result<(), String> {
    let exe = find_file(extracted, exe_name).ok_or_else(|| format!("{exe_name} not in archive"))?;
    let src = exe.parent().ok_or("bad archive layout")?;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let name = entry.file_name();
        if name.to_str().is_some_and(is_shared_library) {
            std::fs::copy(entry.path(), dest.join(&name)).map_err(|e| e.to_string())?;
        }
    }
    // The executable goes in last, under a temporary name, renamed only once fully
    // written: a crash mid-copy never leaves a truncated executable that looks installed.
    let staged = dest.join(format!("{exe_name}.part"));
    std::fs::copy(&exe, &staged).map_err(|e| e.to_string())?;
    std::fs::rename(&staged, dest.join(exe_name)).map_err(|e| e.to_string())?;
    Ok(())
}

/// Download a pinned engine archive (zip or tar.gz) into `dir`, verify its SHA-256, extract it and
/// install the executable + libraries. Shared by the whisper CUDA engine and every
/// CrispASR build; the archive and the extract folder are always removed.
fn install_engine_zip(
    dir: &Path,
    url: &str,
    sha256: &str,
    exe_name: &str,
    progress: Option<&Channel<DownloadProgress>>,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let zip = dir.join("engine.zip");
    let report = |downloaded, total| {
        if let Some(ch) = progress {
            let _ = ch.send(download_progress(downloaded, total));
        }
    };
    download_file(url, &zip, &report, sha256, cancelled)?;
    let tmp = dir.join("extract");
    let result = extract_zip(&zip, &tmp).and_then(|()| copy_engine_files(&tmp, dir, exe_name));
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::remove_file(&zip);
    result
}

fn install_gpu_engine(dir: &Path, on_progress: &Channel<DownloadProgress>) -> Result<(), String> {
    let cancelled = AtomicBool::new(false);
    install_engine_zip(dir, GPU_URL, GPU_SHA256, SERVER_BIN, Some(on_progress), &cancelled)
}

/// Whether an NVIDIA GPU is present and whether the GPU engine is installed.
#[tauri::command]
pub fn gpu_engine_status(app: AppHandle) -> Result<GpuStatus, String> {
    Ok(GpuStatus {
        gpu_present: nvidia_present(),
        downloaded: gpu_dir(&app)?.join(SERVER_BIN).exists(),
        cohere_downloaded: crisp_dirs(&app)?.1.join(crispasr::CRISP_BIN).exists(),
    })
}

/// Download the self-contained NVIDIA (CUDA) engine on demand, streaming progress.
#[tauri::command]
pub async fn download_gpu_engine(
    app: AppHandle,
    stt: State<'_, SttState>,
    settings: State<'_, crate::settings::SettingsState>,
    on_progress: Channel<DownloadProgress>,
) -> Result<(), String> {
    if gpu_dir(&app)?.join(SERVER_BIN).exists() {
        warm_model_in_background(app.clone(), settings.snapshot()?.model.model);
        return Ok(());
    }
    let dir = gpu_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || install_gpu_engine(&dir, &on_progress))
        .await
        .map_err(|e| e.to_string())??;
    // Drop any warm CPU server so the next dictation re-warms on the GPU build
    // (server_exe now prefers engine-cuda/whisper-server.exe).
    let _ = unload(&stt);
    warm_model_in_background(app.clone(), settings.snapshot()?.model.model);
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// CrispASR engine (Cohere Transcribe 2, ADR-012) — downloaded on demand
// ─────────────────────────────────────────────────────────────────────────────

/// One lock per CrispASR install folder: two Cohere downloads (Nano + 2B) would share
/// `engine-crispasr`'s `engine.zip` / `extract` paths. The CUDA folder has its own
/// lock, so its ~800 MB download never stalls a Cohere model download.
static CRISP_CPU_INSTALL: Mutex<()> = Mutex::new(());
static CRISP_CUDA_INSTALL: Mutex<()> = Mutex::new(());

fn install_lock(lock: &'static Mutex<()>) -> std::sync::MutexGuard<'static, ()> {
    // A poisoned `()` lock guards no data, so keep going rather than wedge installs.
    lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Base (CPU, or Metal on macOS) and CUDA install folders of CrispASR in app-data.
fn crisp_dirs(app: &AppHandle) -> Result<(PathBuf, PathBuf), String> {
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok((data.join("engine-crispasr"), data.join("engine-crispasr-cuda")))
}

/// The installed CrispASR build to run: the CUDA one when present (GPU), else the
/// CPU one. `None` when neither is installed.
fn pick_crisp_exe(cpu_dir: &Path, cuda_dir: &Path) -> Option<(PathBuf, bool)> {
    let cuda = cuda_dir.join(crispasr::CRISP_BIN);
    if cuda.exists() {
        return Some((cuda, true));
    }
    let cpu = cpu_dir.join(crispasr::CRISP_BIN);
    cpu.exists().then_some((cpu, false))
}

/// CrispASR executable + whether it is the GPU build.
fn crisp_exe(app: &AppHandle) -> Result<(PathBuf, bool), String> {
    let (cpu_dir, cuda_dir) = crisp_dirs(app)?;
    pick_crisp_exe(&cpu_dir, &cuda_dir)
        // The macOS base build always runs on Metal, so it is GPU too.
        .map(|(exe, cuda)| (exe, cuda || cfg!(target_os = "macos")))
        .ok_or_else(|| {
            "engine not downloaded: CrispASR (download the Cohere model again)".to_string()
        })
}

/// Make sure a CrispASR build exists before a Cohere model is usable: keep an
/// installed build, else fetch the base one for this system (~10 MB CPU build on
/// Windows, ~19 MB Metal build on macOS).
fn ensure_crisp_engine(cpu_dir: &Path, cuda_dir: &Path, cancelled: &AtomicBool) -> Result<(), String> {
    let _install = install_lock(&CRISP_CPU_INSTALL);
    if pick_crisp_exe(cpu_dir, cuda_dir).is_some() {
        return Ok(());
    }
    let asset = crispasr::base_asset(cfg!(target_os = "macos"), crispasr::host_has_avx2_fma());
    install_engine_zip(cpu_dir, asset.url, asset.sha256, crispasr::CRISP_BIN, None, cancelled)
}

/// Download the self-contained NVIDIA build of CrispASR (~800 MB) on demand, so
/// Cohere models run on the GPU (measured ~6x faster for the 2B model).
#[tauri::command]
pub async fn download_cohere_gpu_engine(
    app: AppHandle,
    stt: State<'_, SttState>,
    settings: State<'_, crate::settings::SettingsState>,
    on_progress: Channel<DownloadProgress>,
) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("the Cohere GPU engine is available on Windows only".into());
    }
    let (_, dir) = crisp_dirs(&app)?;
    if !dir.join(crispasr::CRISP_BIN).exists() {
        tauri::async_runtime::spawn_blocking(move || {
            let _install = install_lock(&CRISP_CUDA_INSTALL);
            if dir.join(crispasr::CRISP_BIN).exists() {
                return Ok(());
            }
            let cancelled = AtomicBool::new(false);
            let asset = &crispasr::CUDA_ASSET;
            install_engine_zip(&dir, asset.url, asset.sha256, crispasr::CRISP_BIN, Some(&on_progress), &cancelled)
        })
        .await
        .map_err(|e| e.to_string())??;
    }
    // Re-warm only when the selected model is a Cohere one: its warm CPU server is
    // dropped so the next warm-up picks the CUDA build (pick_crisp_exe prefers it).
    // A selected Whisper model is left alone.
    let selected = settings.snapshot()?.model.model;
    let cohere_selected =
        stt_catalog::model_def(&selected).is_some_and(|m| m.family == ModelFamily::Cohere);
    if cohere_selected {
        let _ = unload(&stt);
        warm_model_in_background(app.clone(), selected);
    }
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Warm server lifecycle + transcription
// ─────────────────────────────────────────────────────────────────────────────

/// Resolve the whisper-server executable: the CUDA build if installed, else the
/// bundled CPU build (resource dir in a bundle, `binaries/` beside src-tauri in dev).
fn server_exe(app: &AppHandle) -> Result<PathBuf, String> {
    let gpu = gpu_dir(app)?.join(SERVER_BIN);
    if gpu.exists() {
        return Ok(gpu);
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(res) = app.path().resource_dir() {
        candidates.push(res.join("binaries").join(SERVER_BIN));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            candidates.push(d.join(SERVER_BIN));
            candidates.push(d.join("binaries").join(SERVER_BIN));
        }
    }
    // dev: src-tauri/binaries
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("binaries")
            .join(SERVER_BIN),
    );
    candidates
        .into_iter()
        .find(|p| p.exists())
        .ok_or_else(|| "whisper-server not found (run scripts/fetch-binaries.mjs)".to_string())
}

/// The engine executable's file name. On macOS it is a static, Metal-enabled build
/// produced by `scripts/fetch-binaries.mjs` (no sibling dylibs), shipped as a Tauri
/// `externalBin` sidecar so it lands in `Contents/MacOS` beside MIA (the `exe.parent()`
/// candidate above) and is code-signed with the bundle.
#[cfg(windows)]
const SERVER_BIN: &str = "whisper-server.exe";
#[cfg(not(windows))]
const SERVER_BIN: &str = "whisper-server";

/// Pick a free localhost port by binding an ephemeral one and releasing it.
fn free_port() -> Result<u16, String> {
    let listener =
        std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    Ok(port)
}

/// `STATUS_DLL_NOT_FOUND` as `ExitStatus::code()` reports it (0xC0000135 as i32).
const STATUS_DLL_NOT_FOUND: i32 = -1_073_741_515;

/// The MSVC runtime that `whisper-server.exe` and its `ggml*.dll` / `whisper.dll`
/// siblings link against — both the bundled CPU build and the downloaded CUDA one.
/// A freshly-installed Windows has neither, and the loader then kills the server
/// with `STATUS_DLL_NOT_FOUND` while naming an *arbitrary* DLL from the dependency
/// graph — usually `cublasLt64_12.dll`, which sends users hunting for a CUDA
/// install they do not need (the CUDA engine is self-contained, ADR-007).
const MISSING_VCREDIST: &str = "The Microsoft Visual C++ Runtime is missing, so the speech engine cannot start. \
     Install \"Microsoft Visual C++ 2015-2022 Redistributable (x64)\" from \
     https://aka.ms/vs/17/release/vc_redist.x64.exe and try again.";

/// True when the MSVC runtime the speech engine links against is installed.
/// Same System32 probe as `nvidia_present`; non-Windows builds are inert (ADR-011).
fn vcredist_present() -> bool {
    #[cfg(windows)]
    {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        let sys32 = Path::new(&root).join("System32");
        ["vcruntime140.dll", "msvcp140.dll"].iter().all(|dll| sys32.join(dll).exists())
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Message for a server that died before accepting connections. Pure so the
/// loader-failure mapping is unit-tested without spawning a process.
fn early_exit_message(code: Option<i32>) -> String {
    match code {
        Some(STATUS_DLL_NOT_FOUND) => MISSING_VCREDIST.to_string(),
        Some(code) => format!("speech engine exited before it was ready (code {code})"),
        None => "speech engine exited before it was ready".to_string(),
    }
}

/// How a freshly spawned engine signals it can serve.
#[derive(Clone, Copy)]
enum Readiness {
    /// whisper-server only accepts TCP once the model is loaded.
    TcpAccept,
    /// CrispASR listens at once; `/health` turns 200 after the model loads.
    Health,
}

fn engine_ready(readiness: Readiness, port: u16) -> bool {
    match readiness {
        Readiness::TcpAccept => TcpStream::connect(("127.0.0.1", port)).is_ok(),
        Readiness::Health => crispasr::health_ok(port),
    }
}

/// Block until the engine on `port` can serve, or time out.
///
/// Polls the child too: a mis-linked server dies in milliseconds, so waiting out the
/// full warm timeout (up to 5 min on `cohere-transcribe-2`) would bury the real cause.
fn wait_for_server(child: &mut Child, port: u16, readiness: Readiness, timeout: Duration) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if engine_ready(readiness, port) {
            return Ok(());
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(early_exit_message(status.code()));
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    Err("speech engine did not become ready in time".into())
}

fn warm_timeout(model: &str) -> Duration {
    match model {
        "large-v3-turbo" => Duration::from_secs(180),
        _ => Duration::from_secs(90),
    }
}

fn spawn_server(exe: &Path, args: &[String]) -> Result<Child, String> {
    // Preflight: without the MSVC runtime the child dies in the loader and Windows
    // shows *its own* modal naming a DLL that is present, which MIA cannot intercept.
    // Fail here instead, with the fix.
    if !vcredist_present() {
        return Err(MISSING_VCREDIST.to_string());
    }
    let mut cmd = std::process::Command::new(exe);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW — no console flash
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to start the speech engine: {e}"))?;

    // Keep only the speech engine (whisper-server or CrispASR) in MIA's kill-on-close
    // job. If MIA is force-killed, Windows closes the job handle and terminates the
    // server even though Rust destructors do not run. Unrelated updater/helper
    // children remain untouched.
    if let Err(error) = crate::process_tree::attach(&child) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }

    Ok(child)
}

/// Everything needed to start one warm engine process.
struct Launch {
    exe: PathBuf,
    args: Vec<String>,
    gpu: bool,
    readiness: Readiness,
    timeout: Duration,
}

/// whisper-server launch for a Whisper model (the CUDA build when installed).
fn whisper_launch(app: &AppHandle, def: &ModelDef, port: u16, threads: usize) -> Result<Launch, String> {
    let model_path = require_model(app, def)?.join(def.files[0].file);
    // Silero VAD must be present too (downloaded alongside the model) — it's passed to
    // the server so recognition is VAD-gated (anti-hallucination).
    let vad_path = require_vad(app)?;
    let exe = server_exe(app)?;
    // The macOS build always runs on Metal (fetch-binaries.mjs), so it is GPU too.
    let gpu = cfg!(target_os = "macos") || exe.starts_with(gpu_dir(app)?);
    let args = server_args(&model_path, &vad_path, port, threads);
    Ok(Launch { exe, args, gpu, readiness: Readiness::TcpAccept, timeout: warm_timeout(def.id) })
}

/// CrispASR launch for a Cohere model (the CUDA build when installed; Metal on macOS).
fn cohere_launch(app: &AppHandle, def: &ModelDef, port: u16, threads: usize) -> Result<Launch, String> {
    let model_path = require_model(app, def)?.join(def.files[0].file);
    let vad_path = require_vad(app)?;
    let (exe, gpu) = crisp_exe(app)?;
    let args = crispasr::server_args(&model_path, &vad_path, port, threads);
    Ok(Launch { exe, args, gpu, readiness: Readiness::Health, timeout: crispasr::warm_timeout(def.id) })
}

/// Whether `model` would start on a GPU build right now: the CUDA build is preferred
/// once installed (both macOS engines are always Metal).
fn wants_gpu(app: &AppHandle, def: &ModelDef) -> Result<bool, String> {
    match def.family {
        ModelFamily::Whisper => {
            Ok(cfg!(target_os = "macos") || server_exe(app)?.starts_with(gpu_dir(app)?))
        }
        ModelFamily::Cohere => Ok(crisp_exe(app)?.1),
        ModelFamily::TinyAsr => Ok(false),
    }
}

/// True when the warm engine already holds `model` on the wanted build (CPU/GPU).
fn warm_matches(state: &SttState, model: &str, gpu: bool) -> Result<bool, String> {
    let guard = state.engine.lock().map_err(|_| "stt state poisoned".to_string())?;
    Ok(guard.as_ref().is_some_and(|s| s.model == model && s.gpu == gpu))
}

/// Free the warm engine, if any, *before* loading its replacement, so two multi-GB
/// models never sit in RAM together.
fn drop_warm_engine(state: &SttState) -> Result<(), String> {
    let mut guard = state.engine.lock().map_err(|_| "stt state poisoned".to_string())?;
    *guard = None;
    Ok(())
}

type LaunchPlan = fn(&AppHandle, &ModelDef, u16, usize) -> Result<Launch, String>;

/// Spawn a sidecar for `def` and wait until it can serve.
fn start_sidecar(
    app: &AppHandle,
    state: &SttState,
    def: &ModelDef,
    plan: LaunchPlan,
) -> Result<WarmEngine, String> {
    let port = free_port()?;
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let launch = plan(app, def, port, threads)?;
    drop_warm_engine(state)?;
    // Dropping the sidecar on the error path kills the half-started process.
    let mut sidecar = Sidecar { child: spawn_server(&launch.exe, &launch.args)?, port };
    wait_for_server(&mut sidecar.child, port, launch.readiness, launch.timeout)?;
    let runtime = Runtime::Sidecar(sidecar);
    Ok(WarmEngine { model: def.id.into(), gpu: launch.gpu, family: def.family, runtime })
}

/// Load TinyASR into MIA's own memory (CPU only).
fn load_tinyasr(app: &AppHandle, state: &SttState, def: &ModelDef) -> Result<WarmEngine, String> {
    let dir = require_model(app, def)?;
    drop_warm_engine(state)?;
    let runtime = Runtime::InProcess(Arc::new(tinyasr_engine::Engine::load(&dir)?));
    Ok(WarmEngine { model: def.id.into(), gpu: false, family: def.family, runtime })
}

fn warm_model_inner(app: &AppHandle, state: &SttState, model: &str) -> Result<(), String> {
    let def = offered_def(model)?;
    // Already warm with this model on the preferred build → nothing to do. A GPU engine
    // installed meanwhile (even one that raced an in-flight warm-up) makes the builds
    // differ, so the server restarts on the GPU build.
    if warm_matches(state, model, wants_gpu(app, def)?)? {
        return Ok(());
    }
    let warm = match def.family {
        ModelFamily::Whisper => start_sidecar(app, state, def, whisper_launch)?,
        ModelFamily::Cohere => start_sidecar(app, state, def, cohere_launch)?,
        ModelFamily::TinyAsr => load_tinyasr(app, state, def)?,
    };
    let mut guard = state.engine.lock().map_err(|_| "stt state poisoned".to_string())?;
    *guard = Some(warm);
    Ok(())
}

/// Keep model selection and inference in one slot so a racing warm-up cannot
/// put another model's output under this model's label.
pub fn recognize_model(
    app: &AppHandle, state: &SttState, model: &str, samples: &[f32],
    language: Option<&str>, prompt: Option<&str>,
) -> Result<Transcript, String> {
    let _loading = state.loading.lock().map_err(|_| "stt state poisoned".to_string())?;
    warm_model_inner(app, state, model)?;
    transcribe_chunk(state, samples, language, prompt)
}

/// Warm the selected model without blocking Tauri startup or settings IPC.
pub fn warm_model_in_background(app: AppHandle, model: String) {
    if let Some(state) = app.try_state::<SttState>() {
        if let Ok(mut target) = state.warm_target.lock() {
            *target = Some(model.clone());
        }
    }

    tauri::async_runtime::spawn_blocking(move || {
        let Some(state) = app.try_state::<SttState>() else {
            return;
        };
        let Ok(_loading) = state.loading.lock() else {
            crate::dlog!("[stt] background warm skipped: stt state poisoned");
            return;
        };
        let still_target = state
            .warm_target
            .lock()
            .map(|target| target.as_deref() == Some(model.as_str()))
            .unwrap_or(false);
        if !still_target {
            return;
        }

        let result = warm_model_inner(&app, &state, &model);
        if let Ok(mut target) = state.warm_target.lock() {
            if target.as_deref() == Some(model.as_str()) {
                *target = None;
            }
        }
        if let Err(e) = result {
            crate::dlog!("[stt] background warm skipped: {e}");
        }
    });
}

/// Transcribe one endpointed utterance (16 kHz mono f32 PCM) against the warm
/// engine. In-process hot path — called by the dictation orchestrator, NOT a
/// command, so an utterance never round-trips through the webview. `language` None lets
/// the engine detect it, which takes one more pass over the audio than a pinned one.
pub fn transcribe_chunk(
    state: &SttState,
    samples: &[f32],
    language: Option<&str>,
    prompt: Option<&str>,
) -> Result<Transcript, String> {
    let (target, family) = {
        let guard = state.engine.lock().map_err(|_| "stt state poisoned".to_string())?;
        let warm = guard.as_ref().ok_or("no model warm")?;
        (warm.runtime.target(), warm.family)
    };
    // Cohere returns an empty transcript (HTTP 200) for a language it was not
    // trained on, and TinyASR has no model for it — refuse it here so the user sees
    // why nothing was typed.
    let language = stt_catalog::checked_language(family, language)?;
    match target {
        Target::Port(port) => post_utterance(port, family, samples, language, prompt),
        Target::InProcess(engine) => engine.transcribe(samples, language, prompt),
    }
}

/// Send one utterance to the sidecar on `port` as an in-memory WAV.
fn post_utterance(
    port: u16,
    family: ModelFamily,
    samples: &[f32],
    language: Option<&str>,
    prompt: Option<&str>,
) -> Result<Transcript, String> {
    // Single canonical rounding quantizer (audio.rs) — no truncating duplicate here.
    let pcm: Vec<i16> = samples.iter().map(|&x| crate::audio::f32_to_s16(x)).collect();
    let wav = wav_from_pcm16(&pcm, 16_000, 1);
    let boundary = "----miaformboundary";
    let fields_owned = request_fields(family, language, prompt);
    let fields: Vec<(&str, &str)> =
        fields_owned.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let body = multipart_body(boundary, &wav, &fields);

    let resp = ureq::post(inference_url(port))
        .header("Content-Type", &format!("multipart/form-data; boundary={boundary}"))
        .send(body.as_slice())
        .map_err(|e| format!("{} failed: {e}", family.engine_label()))?;
    let mut text = String::new();
    resp.into_body()
        .into_reader()
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    Ok(match family {
        ModelFamily::Cohere => Transcript {
            text: crispasr::parse_text(&text),
            language: None,
        },
        // TinyASR has no sidecar, so only whisper-server is left.
        ModelFamily::Whisper | ModelFamily::TinyAsr => parse_inference(&text),
    })
}

/// Free the warm engine and its RAM (also runs on app exit via `Drop`).
pub fn unload(state: &SttState) -> Result<(), String> {
    state.retain_comparisons(&[]);
    if let Ok(mut target) = state.warm_target.lock() {
        *target = None;
    }
    drop_warm_engine(state)
}

/// Current warm-engine status for the UI.
#[tauri::command]
pub fn warm_status(state: tauri::State<'_, SttState>) -> Result<WarmStatus, String> {
    let target_model = state
        .warm_target
        .lock()
        .map_err(|_| "stt state poisoned".to_string())?
        .clone();
    let idle_family = target_model
        .as_deref()
        .and_then(stt_catalog::model_def)
        .map_or(ModelFamily::Whisper, |m| m.family);
    let guard = state.engine.lock().map_err(|_| "stt state poisoned".to_string())?;
    let warming = target_model.is_some();
    Ok(match guard.as_ref() {
        Some(s) => WarmStatus {
            loaded: true,
            model: Some(s.model.clone()),
            warming,
            target_model,
            backend: s.family.backend_name().into(),
            gpu: s.gpu,
        },
        None => WarmStatus {
            loaded: false,
            model: None,
            warming,
            target_model,
            backend: idle_family.backend_name().into(),
            gpu: false,
        },
    })
}

/// Exercise the same local servers without opening a microphone or a webview.
#[cfg(all(test, target_os = "macos"))]
pub(crate) fn compare_test_clip(dir: &Path, id: &str, samples: &[f32]) -> Result<Transcript, String> {
    let models = dir.join("models");
    if id == "tinyasr" {
        return tinyasr_engine::Engine::load(&models)?.transcribe(samples, Some("pt"), None);
    }
    let port = free_port()?;
    let model = models.join(offered_def(id)?.files[0].file);
    let args = crispasr::server_args(&model, &models.join(VAD_FILENAME), port, 4);
    let exe = dir.join("engine-crispasr/crispasr");
    let mut server = Sidecar { child: spawn_server(&exe, &args)?, port };
    wait_for_server(&mut server.child, port, Readiness::Health, crispasr::warm_timeout(id))?;
    post_utterance(port, ModelFamily::Cohere, samples, Some("pt"), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn early_exit_maps_loader_failure_to_the_vcredist_fix() {
        // The loader-failure code must point at the MSVC runtime, not at the DLL
        // Windows happens to name (usually cublasLt64_12.dll, which is present).
        let msg = early_exit_message(Some(STATUS_DLL_NOT_FOUND));
        assert!(msg.contains("Visual C++"), "{msg}");
        assert!(msg.contains("vc_redist.x64.exe"), "{msg}");
        assert!(!msg.contains("cublas"), "{msg}");

        // Any other early exit stays generic and keeps the code for diagnosis.
        let other = early_exit_message(Some(3));
        assert!(other.contains("code 3"), "{other}");
        assert!(!other.contains("Visual C++"), "{other}");
        assert!(!early_exit_message(None).contains("Visual C++"));
    }

    // NOTE: the f32→i16 quantizer is now the single canonical `audio::f32_to_s16`
    // (rounding, clamped) — its clamp/round behavior is covered in audio.rs tests.

    #[test]
    fn progress_of_a_multi_file_model_never_goes_back() {
        // Two files of 100 and 300 bytes: the second starts where the first ended.
        assert_eq!(model_progress(0, 100, 400).percent, 25.0);
        assert_eq!(model_progress(100, 0, 400).percent, 25.0);
        let done = model_progress(100, 300, 400);
        assert_eq!((done.percent, done.downloaded, done.total), (100.0, 400, Some(400)));
        // A server sending more than pinned never passes 100 (the hash check fails it).
        assert_eq!(model_progress(100, 900, 400).percent, 100.0);
        assert_eq!(download_progress(5, None).percent, 0.0);
    }

    #[test]
    fn wav_header_is_canonical() {
        let wav = wav_from_pcm16(&[0, 1, -1], 16_000, 1);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[36..40], b"data");
        // 44-byte header + 3 samples * 2 bytes
        assert_eq!(wav.len(), 44 + 6);
        // sample rate at offset 24 (LE)
        assert_eq!(u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]), 16_000);
        // channels at offset 22
        assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 1);
        // data length at offset 40
        assert_eq!(u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]), 6);
    }

    #[test]
    fn multipart_structure() {
        let body = multipart_body("BND", b"\x00\x01", &[("temperature", "0.0")]);
        let s = String::from_utf8_lossy(&body);
        assert!(s.contains("--BND\r\n"));
        assert!(s.contains("name=\"temperature\""));
        assert!(s.contains("name=\"file\"; filename=\"audio.wav\""));
        assert!(s.contains("Content-Type: audio/wav"));
        assert!(s.trim_end().ends_with("--BND--"));
    }

    #[test]
    fn inference_url_format() {
        assert_eq!(inference_url(8765), "http://127.0.0.1:8765/inference");
    }

    #[test]
    fn server_args_has_model_host_port_threads() {
        let a = server_args(Path::new("m.bin"), Path::new("vad.bin"), 8765, 8);
        assert!(a.windows(2).any(|w| w[0] == "-m" && w[1] == "m.bin"));
        assert!(a.windows(2).any(|w| w[0] == "--host" && w[1] == "127.0.0.1"));
        assert!(a.windows(2).any(|w| w[0] == "--port" && w[1] == "8765"));
        assert!(a.windows(2).any(|w| w[0] == "-t" && w[1] == "8"));
    }

    #[test]
    fn server_args_enable_vad_with_model() {
        let a = server_args(Path::new("m.bin"), Path::new("vad.bin"), 8765, 8);
        assert!(a.iter().any(|x| x == "--vad"));
        assert!(a.windows(2).any(|w| w[0] == "--vad-model" && w[1] == "vad.bin"));
    }

    // Guards the mid-word-split fix: whisper.cpp's VAD defaults (100 ms / 30 ms)
    // spliced out intra-word dips and produced transcripts like "agu enta".
    #[test]
    fn server_args_tune_vad_against_mid_word_cuts() {
        let a = server_args(Path::new("m.bin"), Path::new("vad.bin"), 8765, 8);
        assert!(a
            .windows(2)
            .any(|w| w[0] == "--vad-min-silence-duration-ms" && w[1] == "2000"));
        assert!(a.windows(2).any(|w| w[0] == "--vad-speech-pad-ms" && w[1] == "400"));
    }

    #[test]
    fn inference_fields_enforce_determinism() {
        let f = inference_fields(Some("pt"), None);
        assert!(f.iter().any(|(k, v)| k == "temperature" && v == "0.0"));
        assert!(f.iter().any(|(k, v)| k == "temperature_inc" && v == "0.0"));
        assert!(f.iter().any(|(k, v)| k == "language" && v == "pt"));
        // a pinned language needs no detection reply
        assert!(f.iter().any(|(k, v)| k == "response_format" && v == "json"));
        let auto = inference_fields(None, None);
        assert!(auto.iter().any(|(k, v)| k == "temperature" && v == "0.0"));
        assert!(auto.iter().any(|(k, v)| k == "temperature_inc" && v == "0.0"));
    }

    #[test]
    fn inference_fields_carry_bias_prompt_when_present() {
        let f = inference_fields(Some("pt"), Some("MIA, Tauri"));
        assert!(f.iter().any(|(k, v)| k == "prompt" && v == "MIA, Tauri"));
        // blank/whitespace bias is dropped, not sent empty
        assert!(!inference_fields(None, Some("   ")).iter().any(|(k, _)| k == "prompt"));
        assert!(!inference_fields(None, None).iter().any(|(k, _)| k == "prompt"));
    }

    #[test]
    fn parse_inference_json_and_fallback() {
        assert_eq!(parse_inference(r#"{"text":"  olá mundo  "}"#).text, "olá mundo");
        assert_eq!(parse_inference("plain text body").text, "plain text body");
        assert_eq!(parse_inference(r#"{"other":1}"#).text, "");
    }

    #[test]
    fn cohere_auto_omits_whisper_language_and_bias_fields() {
        let fields = request_fields(ModelFamily::Cohere, None, Some("MIA"));
        assert!(!fields.iter().any(|(key, _)| key == "language" || key == "prompt"));
        assert!(fields.iter().any(|(key, value)| key == "response_format" && value == "json"));
    }

    // Regression: without the field, whisper-server decodes as English (its `-l`
    // default), so "Automatic" never detected anything.
    #[test]
    fn automatic_asks_the_engine_to_detect_the_language() {
        let f = request_fields(ModelFamily::Whisper, None, None);
        assert!(f.iter().any(|(k, v)| k == "language" && v == "auto"));
        // Only this reply names the language; the cleanup rules depend on it.
        assert!(f.iter().any(|(k, v)| k == "response_format" && v == "verbose_json"));
        assert!(f.iter().any(|(k, v)| k == "no_language_probabilities" && v == "true"));
    }

    #[test]
    fn parse_inference_reads_the_detected_language() {
        let t = parse_inference(
            r#"{"task":"transcribe","language":"portuguese","duration":0.8,"text":" Bom dia.\n","segments":[]}"#,
        );
        assert_eq!(t.text, "Bom dia.");
        assert_eq!(t.language.as_deref(), Some("portuguese"));
        // A pinned request gets the short reply, which names no language.
        assert_eq!(parse_inference(r#"{"text":" Bom dia.\n"}"#).language, None);
        assert_eq!(parse_inference("plain text body").language, None);
    }

    // Regression: whisper-server ends each decode segment with `\n`, and the
    // boundary can land mid-word — deleting (not spacing) newlines rebuilds the
    // word, while new-word segments keep their own leading space.
    #[test]
    fn parse_inference_deletes_segment_newlines_mid_word() {
        assert_eq!(
            parse_inference(
                "{\"text\":\" chegarem ao cons\\nenso da melhor opção possível.\\n Acho que aguenta\\n.\\n\"}"
            )
            .text,
            "chegarem ao consenso da melhor opção possível. Acho que aguenta."
        );
        assert_eq!(parse_inference("{\"text\":\" linha\\r\\numa\\n\"}").text, "linhauma");
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("mia-stt-{tag}-{nonce}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn pick_crisp_exe_prefers_cuda_then_cpu() {
        let root = temp_dir("crisp");
        let (cpu, cuda) = (root.join("cpu"), root.join("cuda"));
        std::fs::create_dir_all(&cpu).unwrap();
        std::fs::create_dir_all(&cuda).unwrap();
        assert!(pick_crisp_exe(&cpu, &cuda).is_none());
        std::fs::write(cpu.join(crispasr::CRISP_BIN), b"x").unwrap();
        assert_eq!(pick_crisp_exe(&cpu, &cuda), Some((cpu.join(crispasr::CRISP_BIN), false)));
        std::fs::write(cuda.join(crispasr::CRISP_BIN), b"x").unwrap();
        assert_eq!(pick_crisp_exe(&cpu, &cuda), Some((cuda.join(crispasr::CRISP_BIN), true)));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn copy_engine_files_installs_exe_and_libraries_only() {
        let root = temp_dir("copy");
        let src = root.join("extract").join("build");
        let dest = root.join("dest");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dest).unwrap();
        for f in ["crispasr.exe", "ggml.dll", "OpenBLAS.DLL", "libc2pa_c.dylib", "crispasr-quantize.exe", "LICENSE"] {
            std::fs::write(src.join(f), b"x").unwrap();
        }
        copy_engine_files(&root.join("extract"), &dest, "crispasr.exe").unwrap();
        assert!(dest.join("crispasr.exe").exists());
        assert!(dest.join("ggml.dll").exists());
        assert!(dest.join("OpenBLAS.DLL").exists());
        // Without it the macOS build dies in the loader.
        assert!(dest.join("libc2pa_c.dylib").exists());
        assert!(!dest.join("crispasr-quantize.exe").exists());
        assert!(!dest.join("LICENSE").exists());
        assert!(!dest.join("crispasr.exe.part").exists());
        assert!(copy_engine_files(&root.join("extract"), &dest, "missing.exe").is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn missing_files_never_count_as_downloaded() {
        let dir = temp_dir("valid");
        // No files at all: never downloaded, whatever the engine state.
        assert!(!valid_downloaded_model(&dir, "cohere-transcribe-2-nano", true));
        assert!(!valid_downloaded_model(&dir, "large-v3-turbo", true));
        assert!(!valid_downloaded_model(&dir, "tinyasr", false));
        assert!(!valid_downloaded_model(&dir, "unknown-id", true));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_cohere_needs_the_crisp_engine() {
        assert!(engine_installed_for(ModelFamily::Whisper, false));
        assert!(engine_installed_for(ModelFamily::TinyAsr, false));
        assert!(engine_installed_for(ModelFamily::Cohere, true));
        assert!(!engine_installed_for(ModelFamily::Cohere, false));
    }
}
