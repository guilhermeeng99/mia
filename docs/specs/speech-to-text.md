# Speech-to-Text Feature Spec

> **Status**: Phase 1 — engine implemented (whisper-server sidecar, ADR-004 revised default): model registry + on-demand download (progress `Channel`, `.part` rename), optional CUDA engine fetch, warm server lifecycle (spawn/wait/Drop), in-memory `transcribe_chunk`, and the `warm_status` command — all complete; pure helpers cargo-tested. whisper-rs in-process as a later optimization.
> **Last updated**: 2026-12-31
> **Coverage**: all sections drafted · second engine **Cohere Transcribe 2** via CrispASR added (ADR-012; Windows, and macOS on Apple Silicon since 2026-12-27) · third engine **TinyASR**, in process, added (ADR-013; every platform)
> **Environment**: desktop (Windows, native)

The **STT engine** is the recognition stage of MIA's dictation pipeline (hotkey → capture → VAD → **STT** → cleanup → inject). It takes a finished utterance as 16 kHz mono PCM (handed off by [audio-capture.md](audio-capture.md) once Silero VAD has endpointed the speech) and returns a raw transcript, which the deterministic cleanup module ([text-cleanup.md](text-cleanup.md)) then polishes before injection ([text-injection.md](text-injection.md)). The whole-pipeline orchestration lives in [dictation.md](dictation.md); this spec owns only the engine: loading a Whisper model, keeping it **warm/resident**, and transcribing chunks with fixed anti-hallucination settings. It is the heart of **Phase 1 — Core Dictation MVP** (see [../ROADMAP.md](../ROADMAP.md)) and implements [ADR-003](architecture.md#adr-003-whisper-whispercpp-as-the-stt-engine) (Whisper for faithful pt-BR), [ADR-004](architecture.md#adr-004-warmresident-stt-for-live-dictation) (warm/resident model), and [ADR-007](architecture.md#adr-007-on-demand-model-download--cpu-bundled--optional-cuda-engine) (on-demand models + CUDA engine + fixed anti-hallucination defaults). The engine keeps the useful parts of Toolzy's file-transcription implementation — model registry, Hugging Face URLs, `.part` downloads, progress streaming, and CUDA engine acquisition — but adapts the runtime path to MIA's live dictation shape: cpal mic PCM into a warm `whisper-server`, not ffmpeg into a cold `whisper-cli`.

**Scope decisions** (locked at design time — 2026-05-28):

- **Engine — Whisper via whisper.cpp.** Chosen for faithful **Brazilian Portuguese**: Whisper is trained on broad multilingual data with strong pt-BR coverage, whereas NVIDIA's Parakeet/Canary are trained on **European** Portuguese (NVIDIA's own model cards note the pt-BR drop) and Parakeet is ASR-only. Whisper also covers 100 languages, is MIT-licensed, and integrates as a clean self-contained engine ([ADR-003](architecture.md#adr-003-whisper-whispercpp-as-the-stt-engine)).
- **Warm/resident model — NOT cold per-utterance spawn.** Live dictation cannot pay a multi-second model load on every push-to-talk. The model loads **once** and stays in RAM. **MVP default mechanism: `whisper-server`** (whisper.cpp's HTTP server) spawned as a warm sidecar that MIA POSTs PCM to — chosen because it is **cmake-free** (a prebuilt binary, fetched via Toolzy's pattern) and builds out of the box, while still loading the model only once. **Later optimization: `whisper-rs` in-process** (lowest latency, no IPC/localhost hop, no shell capability), deferred because it builds whisper.cpp via cmake. Both sit behind one `SttBackend` trait. Either way this is the **key divergence from Toolzy**, which cold-spawns `whisper-cli` per run ([ADR-004](architecture.md#adr-004-warmresident-stt-for-live-dictation)). _(Revised 2026-05-28 — the build-toolchain audit found cmake absent; see ADR-004's revision note.)_
- **No ffmpeg, no temp WAV, no file output on the live path.** `cpal` already captures exactly the 16 kHz mono PCM Whisper wants, so the old file-transcription machinery (`preprocess_to_wav`, temp paths, output transcript path, per-run result builder) is **skipped** on live dictation. Those pieces remain a useful shape for a deferred Phase 5 file-transcription feature, but the live path sends the transcript straight to cleanup + injection, never to disk; audio stays in memory ([ADR-001](architecture.md#adr-001-native-on-device-privacy-first)).
- **Model choice favours latency (dictation), not max fidelity (Toolzy).** Toolzy defaults to `large-v3` (slowest, most faithful) because correctness-over-speed is its goal. **MIA's live default favours responsiveness** — `cohere-transcribe-2-nano`, the best balance of accuracy, latency and size, with `cohere-transcribe-2` and `large-v3-turbo` selectable for users who want them and `tinyasr` for the smallest download. A two-second wait is fine for a one-off file transcription; it is unacceptable when typing at the cursor. See §4 and rule 6.
- **Anti-hallucination defaults are fixed, always on, never user-tunable.** Every recognition runs with **Silero VAD** + **greedy decoding (temperature 0)** + **no temperature fallback ladder** + **no cross-utterance context conditioning**. With the MVP **whisper-server** backend these are enforced **per request** on `/inference`: `temperature=0.0` **and** `temperature_inc=0.0` (which disables whisper's temperature-fallback ladder — the equivalent of whisper-CLI's `--no-fallback`), and each `/inference` call is **independent/stateless**, so no previous transcript conditions the next (the equivalent of whisper-CLI's `--max-context 0`). Those two literal CLI flags are *not* passed (and are not needed) with whisper-server; the in-process whisper-rs path maps the same policy to `FullParams` (greedy, temperature 0, `no_context = true`). These prevent Whisper's known failure mode (inventing/looping text over silence or between utterances) and are pinned engine settings, not knobs ([ADR-007](architecture.md#adr-007-on-demand-model-download--cpu-bundled--optional-cuda-engine), rules 7–8).
- **Models download on demand; CPU bundled, CUDA optional.** The models are 68 MiB–2.2 GB, so they are fetched once from Hugging Face to app-data and reused, behind a clear **download gate**. The CPU whisper.cpp build is bundled (works everywhere); on NVIDIA the user can one-click download a self-contained **CUDA** engine (~7–10× faster). Lifts Toolzy's download + GPU-engine machinery wholesale ([ADR-007](architecture.md#adr-007-on-demand-model-download--cpu-bundled--optional-cuda-engine)).
- **Second engine — Cohere Transcribe 2 via CrispASR** (added 2026-12-08). Two Cohere models (`cohere-transcribe-2-nano`, `cohere-transcribe-2`) run on a warm CrispASR sidecar with the same warm / Silero-VAD / stateless policy; they understand 14 languages, take no bias prompt, and are downloaded on demand together with the CrispASR engine (Windows x64 and macOS on Apple Silicon). Cohere Nano is the default since 2026-12-31 ([ADR-012](architecture.md#adr-012-cohere-transcribe-2-via-a-crispasr-sidecar-second-stt-engine)).
- **Optional third engine — TinyASR, in process** (added 2026-12-31). One catalog entry (`tinyasr`, ~68 MiB) that runs inside MIA on the CPU, with no sidecar; 75 selectable codes (six in the base download); takes the dictionary bias ([ADR-013](architecture.md#adr-013-tinyasr-in-process-third-stt-engine)).

---

## 1. Inputs / Outputs

MIA is a live dictation app, so the engine is framed around **audio in → text out**, not file formats.

| Aspect | This feature |
|---|---|
| **Trigger** | An endpointed utterance handed off from [audio-capture.md](audio-capture.md) (VAD detected speech-end, or push-to-talk released — see [hotkeys.md](hotkeys.md)). The engine itself exposes in-process `warm_model` / `transcribe_chunk` / `unload` helpers; it does not own the hotkey. |
| **Audio in** | 16 kHz **mono** PCM `f32` samples (cpal capture), already in Whisper's required format — **no ffmpeg, no resample, no temp WAV**. One utterance's worth of samples per `transcribe_chunk`. |
| **Text in** | N/A (the transcript is produced here). |
| **Text out** | Raw UTF-8 transcript string + the detected language by name (none for forced languages or CrispASR), returned to the dictation orchestrator → cleanup → injection. Never written to disk. |
| **Target** | The dictation pipeline (in-process). Not a window — injection is a separate stage. |
| **Language** | Auto-detect (default) or forced; **pt-BR** and **English** first-class; 100 Whisper languages supported. |

Engine: **whisper.cpp** via a warm **whisper-server** sidecar (MVP default, cmake-free) or **whisper-rs** in-process (later optimization); **Silero VAD** (`ggml-silero-v6.2.0.bin`) gates silence inside Whisper *and* is reused for live endpointing in [audio-capture.md](audio-capture.md) — the same downloaded `.bin`. The audio buffer **never touches disk** (ADR-001): samples flow from the cpal ring buffer straight into the warm model.

---

## 2. Engine Contract (Rust)

Rust is the engine; the Svelte UI is a thin webview that only calls typed `invoke()` wrappers (see [architecture.md](architecture.md)). All commands return `Result<T, String>` — no panics across the IPC boundary ([ADR-006](architecture.md#adr-006-resultt-string-error-model-across-the-rust--ui-ipc)).

**Module**: `app/src-tauri/src/stt.rs` (adapted from Toolzy's `transcription.rs`).

The warm model lives in managed Tauri `State` so it is loaded once and shared. The latency-critical `transcribe_chunk` is **not** a `#[tauri::command]` on the hot path in v1 — it is called **in-process by the dictation orchestrator** ([dictation.md](dictation.md)) so an utterance never round-trips through the webview. In the **MVP default** (`whisper-server` backend) `transcribe_chunk` POSTs the PCM to the warm local server on `127.0.0.1` and parses the JSON reply; the **in-process optimization** (`whisper-rs`) later removes even that localhost hop. Both are hidden behind the `SttBackend` trait, so the orchestrator code is identical. The commands below are the lifecycle/management surface the UI drives (warm-up at onboarding, model picker, GPU gate).

```rust
// app/src-tauri/src/stt.rs

#[derive(serde::Serialize)]            // rename_all = "camelCase"
struct WhisperModel { id: String, label: String, size_mb: u32, downloaded: bool, recommended: bool,
                      engine: String, /* "whisper" | "cohere" | "tinyAsr" */ languages: Vec<String>, missing_packs: BTreeMap<String,u64>, supports_bias: bool }

#[derive(serde::Serialize)]
struct GpuStatus { gpu_present: bool, downloaded: bool, cohere_downloaded: bool } // nvcuda.dll present; CUDA engine installed; CrispASR build installed for Cohere

#[derive(serde::Serialize)]
struct WarmStatus { loaded: bool, model: Option<String>, backend: String } // "whisperServer" | "crispasr" | "tinyAsr"; gpu flag

#[derive(Debug, PartialEq, Eq)]
struct Transcript { text: String, language: Option<String> } // raw transcript + the detected language, by name ("portuguese"); None for forced languages or CrispASR

/// Warm/resident state: the warm whisper-server child (MVP default) — or, later, the
/// in-process whisper-rs context — plus which model/backend is live. Lives in managed
/// Tauri State; loaded ONCE.
struct SttState { /* Mutex<Option<WarmModel>>, current model id, backend, gpu flag */ }

// ---- lifecycle (in-process helpers, NOT #[tauri::command]; called by the orchestrator/settings) ----

/// Load the chosen model into RAM and keep it resident (warm whisper-server sidecar by
/// default — MVP, cmake-free; in-process whisper-rs is the later optimization). Idempotent:
/// a no-op if the same model+backend is already warm; reloads if the model/backend changed.
/// Err if the model isn't downloaded (require_model) — callers gate with download_whisper_model first.
/// NOT exposed to the UI: an in-process fn called by the dictation orchestrator / settings.
pub fn warm_model(app: &AppHandle, state: &SttState, model: &str) -> Result<(), String>;

/// Whether a model is currently warm, which one, and on which backend/engine.
#[tauri::command]
fn warm_status(state: State<'_, SttState>) -> Result<WarmStatus, String>;

/// Free the resident model (RAM reclaim; e.g. update_settings releasing the model).
/// In-process helper (NOT a command); also runs on app exit via Drop.
pub fn unload(state: &SttState) -> Result<(), String>;

// ---- recognition (called IN-PROCESS by dictation.rs on the hot path; see dictation.md) ----

/// Transcribe one endpointed utterance against the WARM model. Pure recognition:
/// no cleanup, no injection. `language` None ⇒ auto-detect, Some("pt") forces.
/// Always applies the fixed anti-hallucination policy (Silero VAD + greedy temp 0 +
/// temperature_inc 0 so no fallback ladder + stateless per-request = no cross-utterance
/// context). Err if no model is warm.
fn transcribe_chunk(state: &SttState, samples: &[f32], language: Option<&str>, prompt: Option<&str>) -> Result<Transcript, String>;

// ---- model + engine acquisition (reused AS-IS from Toolzy transcription.rs) ----

#[tauri::command]
fn list_whisper_models(app: AppHandle) -> Result<Vec<WhisperModel>, String>;
#[tauri::command]
async fn download_whisper_model(app: AppHandle, model: String, language: Option<String>, on_progress: Channel<DownloadProgress>) -> Result<String, String>;
#[tauri::command]
fn gpu_engine_status(app: AppHandle) -> Result<GpuStatus, String>;
#[tauri::command]
async fn download_gpu_engine(app: AppHandle, stt: State<'_, SttState>, on_progress: Channel<DownloadProgress>) -> Result<(), String>; // stt: hot-swap the warm engine to CUDA after install
#[tauri::command]
async fn download_cohere_gpu_engine(app, stt, settings, on_progress: Channel<DownloadProgress>) -> Result<(), String>; // CrispASR CUDA build, ~800 MB
```

The registry moved from `stt.rs` to `stt_catalog.rs` (`MODELS`, `model_def`, `offered_models`, `supported_languages`, `supports_bias_prompt`, `model_supports_bias`, `checked_language`), and the CrispASR specifics live in `crispasr.rs` (`server_args`, `inference_fields`, `parse_text`, `health_ok`, `warm_timeout`, and the pinned `CPU_ASSET` / `CPU_LEGACY_ASSET` / `CUDA_ASSET` / `METAL_ASSET`, chosen by `base_asset`). The new pure helpers are listed below with the existing ones.

TinyASR lives in `tinyasr_engine.rs` (`Engine::load(dir)`, `Engine::transcribe(samples, language, bias)`), over the vendored crate in `app/src-tauri/vendor/tinyasr/`. The warm state holds either a sidecar process or this in-process engine. `model_files.rs` owns the files on disk (installed check, delete, SHA-256, gzip unpacking); a registry entry lists **one or more** `ModelFile`s, each optionally served gzipped.

**Pure helpers** (`#[cfg(test)]` cargo-tested, no I/O — lifted from Toolzy):

```rust
fn nvidia_present() -> bool;                       // SystemRoot\System32\nvcuda.dll exists (as-is)
fn find_file(dir: &Path, name: &str) -> Option<PathBuf>; // locate exe/DLL in extracted CUDA zip (as-is)
// stt_catalog.rs (registry, Whisper + Cohere families): model_def, offered_models, is_offered, supported_languages,
//   supports_bias_prompt, model_supports_bias, checked_language
// crispasr.rs (CrispASR sidecar): server_args, inference_fields, parse_text, health_ok, warm_timeout

/// The anti-hallucination policy, adapted from Toolzy's CLI `whisper_args`. With the MVP
/// whisper-server backend it is expressed as per-request `/inference` form fields —
/// `inference_fields(language)` emits `temperature=0.0` + `temperature_inc=0.0` (disables the
/// fallback ladder) + `language` (the forced code, or `auto`) + `response_format` (`json`, or
/// `verbose_json` for `auto`: the only reply that names the language); each call is stateless
/// (no cross-utterance context), and `server_args` starts the warm server. cargo-tested to
/// assert every anti-hallucination setting is present regardless of language/model. The later
/// in-process whisper-rs path maps the same policy to `FullParams` (greedy, temperature 0,
/// `no_context = true`, VAD with the Silero model).
fn inference_fields(language: Option<&str>, prompt: Option<&str>) -> Vec<(String, String)>; // anti-hallucination + dictionary bias prompt (whisper-server)
fn server_args(model: &Path, vad_model: &Path, port: u16, threads: usize) -> Vec<String>; // warm-server startup args (incl. Silero --vad-model)
```

- **Backend selection**: the warm **whisper-server** sidecar is the **MVP default** (cmake-free); MIA spawns it once and POSTs PCM to `127.0.0.1` per utterance. **whisper-rs in-process** is the **later optimization** (no IPC/localhost hop, no shell capability), deferred because it builds whisper.cpp via cmake; the same anti-hallucination params map to either backend. The CUDA engine is selected at warm time when `gpu_engine_status` reports it installed (the warm server/engine loads the CUDA build instead of the CPU build) — the dispatch *idea* is Toolzy's `recognize`, but the model is loaded **once** and kept warm, not cold-spawned per run.
- **Native bits**: the **`whisper-server.exe`** binary plus its sibling whisper.cpp `ggml`/`whisper` DLLs must be present at runtime; they are fetched/placed into `app/src-tauri/binaries/` by `app/scripts/fetch-binaries.mjs` (Toolzy's `fetchExeWithDlls` pattern) and shipped via `tauri.conf.json` `bundle.resources` (Windows x64 only — [ADR-011](architecture.md#adr-011-windows-only-v1-deliberate)). The whisper-server backend uses a scoped `shell:allow-spawn`; the later in-process whisper-rs path needs **no shell capability** (privacy/attack-surface win).
- **Error messages** (each maps to a UI/HUD state): `"unknown model: <id>"`, `"model not downloaded: <id>"`, `"model not downloaded: silero VAD"`, `"no model warm"` (transcribe before warm), `"download failed: …"`, `"whisper engine failed: <reason>"`, `"language not supported by Cohere Transcribe 2: <code>. …"`, `"engine not downloaded: CrispASR (…)"`, `"Cohere engine failed: <reason>"`, `"model not available on this system: <id>"`, `"language not supported by TinyASR: <code>. …"`, `"TinyASR engine failed…: <reason>"`, `"integrity check failed for <file>: …"`, `"unpacking <file> failed: …"`. The shared startup errors now say "speech engine" instead of "whisper": `"speech engine exited before it was ready (code N)"`, `"speech engine did not become ready in time"`.
- **Provenance**: `list_whisper_models`, `download_whisper_model`, `download_file` (`.part` rename + SHA-256 verification), `VAD_FILENAME`/`VAD_URL`, `gpu_engine_status`, `download_gpu_engine`, and the CUDA detect→download→extract→place block are the parts adapted from Toolzy's file transcription engine. The live-only pieces (`warm_model`, `transcribe_chunk`, capture integration, HUD orchestration) are MIA-specific.
- **UI wrapper**: `app/src/lib/stt.ts` (`warmModel`, `warmStatus`, `unloadModel`, `listWhisperModels`, `downloadWhisperModel`, `gpuEngineStatus`, `downloadGpuEngine`, `downloadCohereGpuEngine`) — one typed `invoke()` per command. The UI holds **no** recognition logic. Alongside it, the `app/src/lib/activeModel.ts` store holds the selected model and its capabilities (family, languages, bias support), refreshed by the views that change the model.

---

## 3. Business Rules

Numbered, testable.

1. **Warm once, reuse** — `warm_model` loads the model into RAM and keeps it resident. A subsequent `warm_model` for the **same** model+backend is a no-op (already warm); a **different** model/backend reloads. `transcribe_chunk` reuses the resident model and never reloads it ([ADR-004](architecture.md#adr-004-warmresident-stt-for-live-dictation)).
2. **No transcription without a warm model** — `transcribe_chunk` returns `Err("no model warm")` if nothing is warm (the orchestrator warms during onboarding / first hotkey press).
3. **Model required on disk** — `warm_model` checks the model's registry file exists in `models/` (`ggml-<id>.bin` for Whisper, a `.gguf` for Cohere) (`require_model`); if not → `Err("model not downloaded: <id>")` **before** loading. `stt_catalog::model_def` returns `None` for an unknown id → `Err("unknown model: <id>")`. The Silero VAD model is checked too → `Err("model not downloaded: silero VAD")`.
4. **Input format** — `transcribe_chunk` expects 16 kHz **mono** `f32` PCM (cpal native output). No resampling/ffmpeg on the live path; a malformed buffer is a programming error, not a user path.
5. **Language** — `None` ⇒ auto-detect (Whisper picks); `Some(code)` forces it (e.g. `pt`, `en`). Auto-detect has to be **asked for** with `language=auto`: a request without the field is decoded as English, and Portuguese speech comes out translated. The detected language is returned in `Transcript.language` by its English name (`portuguese`), and `cleanup::lang_from_code` turns it into the rule set for [text-cleanup.md](text-cleanup.md). Detecting costs one more encoder pass per utterance (about 1 s with `large-v3-turbo` on an Apple-silicon Mac), so forcing a language is faster. pt-BR and English are first-class; 100 codes accepted (rule 9).
6. **Latency-favouring default model** — the default and the only `recommended` model is `cohere-transcribe-2-nano`, **not** Toolzy's `large-v3`; where no CrispASR build is pinned (rule 17) the default is `large-v3-turbo`. A saved selection of a retired model (`small`, `medium`, `large-v3`) is moved to a successor on load ([settings.md](settings.md) Rule 6). The engine never silently upgrades the model (rule 1).
7. **Silence gating (anti-hallucination, fixed)** — recognition **always** runs with **Silero VAD**, so only detected speech reaches Whisper; silence / non-speech cannot become invented text. Not user-tunable ([ADR-007](architecture.md#adr-007-on-demand-model-download--cpu-bundled--optional-cuda-engine)). The VAD is **tuned against mid-word cuts**: whisper.cpp's defaults (`min-silence 100 ms`, `pad 30 ms`) split segments on tiny intra-word energy dips and splice the halves. `server_args` therefore passes `--vad-min-silence-duration-ms 2000` + `--vad-speech-pad-ms 400` (faster-whisper's proven values): only a ≥2 s pause splits a segment and each segment keeps 400 ms of edge context, while long leading/trailing silence is still trimmed. Additionally — and this was the actual root cause of transcripts like "cons enso" / "agu enta" — whisper-server terminates every internal decode segment with `\n` in the JSON `text`, and a segment boundary can fall **mid-word** (`"ao cons\nenso…"`). Whisper's tokens carry word spacing themselves (a continuation segment starts without a leading space; a new word starts with one), so `parse_inference` **deletes** `\r`/`\n` instead of letting them collapse into spaces, which reconstructs the exact text. Both cargo-tested.
8. **Deterministic decoding (anti-hallucination, fixed)** — recognition **always** uses greedy decoding (temperature 0), **no temperature fallback ladder**, and **no previous-text conditioning** to stop repetition/looping drift between utterances. With whisper-server this is `temperature=0.0` + `temperature_inc=0.0` per `/inference` (the fallback-ladder kill) plus the fact that each `/inference` call is stateless (no cross-utterance context) — i.e. the same effect as whisper-CLI's `--no-fallback` / `--max-context 0`, but achieved via the server's request fields rather than those literal flags. `inference_fields` always emits them; cargo-tested.
9. **Empty / no-speech utterance** — if VAD finds no speech, recognition returns an **empty** string (`Ok`, never hallucinated text); the orchestrator injects nothing and returns the HUD to Idle.
10. **GPU when available** — if `gpu_engine_status.downloaded` is true (and `gpu_present`), `warm_model` loads the **CUDA** engine/build (≈7–10× faster); otherwise the bundled **CPU** build. No NVIDIA ⇒ CPU, transparently.
11. **Download integrity** — `download_whisper_model`, `download_gpu_engine`, and the release-time CPU binary fetch stream to a `.part` file, verify a pinned SHA-256, and rename only after the hash matches. An interrupted or tampered download leaves **no** trusted model/engine in place. Progress is reported via the `Channel` (reused from Toolzy `download_file`). `list_whisper_models` uses an exact byte-size check for the UI so the Hub opens without hashing multi-GB files; the full SHA-256 check still runs before download reuse, warm-up, and use. A hash mismatch deletes the `.part`, so no unverified file is left behind.
12. **Unload frees RAM** — `unload` drops the resident context; subsequent `transcribe_chunk` → `Err("no model warm")` until re-warmed.
13. **Engine by model family** — every registry entry is `whisper`, `cohere` or `tinyAsr`. `warm_model` starts `whisper-server` for Whisper and CrispASR (`--server --backend cohere_v2 -m <gguf> --transcript-mode verbatim`) for Cohere. Switching family is an ordinary model swap: the old server is dropped before the new one spawns, so two models never share RAM. TinyASR is the third family: no process is started, the models are loaded into MIA's memory, and the previous engine is freed first all the same (an utterance already being recognized keeps them until it returns).
14. **Cohere readiness** — CrispASR listens before the model loads, so `warm_model` waits for `GET /health` = 200 (503 while loading) instead of a TCP accept; limit 120 s (300 s for the 2B).
15. **Cohere languages** — CrispASR's server returns no language, so with Automatic the cleanup picks the pt or en rules from the transcript itself (`cleanup/guess.rs`): only words exclusive to one of them count, and without that evidence the cleanup stays language-neutral. Cohere accepts `None` (its own detection) or one of 14 codes (`ar de el en es fr it ja ko nl pl pt vi zh`). Additional languages like Hindi require explicit download in Models of a pinned optional pack. Cache only the last optional pack. Delete removes all packs. An unknown code is refused by `transcribe_chunk` with `Err("language not supported by Cohere Transcribe 2: <code>. …")` before the request, because CrispASR would answer HTTP 200 with an empty transcript. The UI disables the other languages (dictation language and per-app rules) while a Cohere model is active, flags existing per-app rules that use one, and the Models view warns when the pinned dictation language does not fit the selected model.
16. **No bias prompt for Cohere** — CrispASR requests never carry `prompt` (cohere_v2 ignores it) and the orchestrator does not build one (`stt_catalog::model_supports_bias`). The dictionary's replacement pass still runs on every transcript.
17. **Cohere engine acquisition** — downloading a Cohere model first makes sure a CrispASR build is installed: an installed CUDA or CPU build is kept; otherwise the CPU build for this processor (AVX2+FMA → `cpu`, else `cpu-legacy`) is fetched from the pinned v0.8.57 release, SHA-256 verified. On macOS the base build is the `macos-arm64` one (~19 MB, Metal, reported as GPU), so there is no separate GPU engine. A Cohere model counts as downloaded only when its GGUF, the Silero VAD and a CrispASR build are all present. The CUDA build (~800 MB) is a separate opt-in (`download_cohere_gpu_engine`, shown only with an NVIDIA GPU and a downloaded Cohere model) and is preferred when installed. Installing it re-warms the selected model on the CUDA build when it is a Cohere model; a selected Whisper model is left as is. Engine archives install shared libraries (`.dll` / `.dylib`) first and the executable last, so an interrupted install never looks complete. Deleting a Cohere model keeps the shared engine. Installs into the same folder are serialised (one lock for the CPU folder, one for the CUDA folder) and the executable is copied under a temporary name, renamed only once complete. Cohere models are offered and accepted only where a pinned build exists (`crispasr::SUPPORTED`: Windows, or macOS on Apple Silicon): `download_whisper_model` and `warm_model` refuse them elsewhere with `Err("model not available on this system: <id>")`. `download_cohere_gpu_engine` runs on Windows only.
18. **Verbatim Cohere output** — `--transcript-mode verbatim` keeps fillers in the raw transcript; MIA's cleanup toggles decide what to drop, exactly as with Whisper. CrispASR joins VAD segments with spaces, so `crispasr::parse_text` turns any line break into a space (Whisper's parser deletes them, rule 7).
19. **Model scores (Models view)** — each model row shows four 0–10 scores instead of fidelity/latency labels: **Precision** uses the selected language's [published benchmark](https://dkaraush.github.io/tinyasr/benchmark.html) (FLEURS first, otherwise the first shared test for that language). Use the benchmark's WER or CER and show the raw percentage and corpus. Score = max(0, 10 − error percentage / 10). No language, missing data or incompatible model means no precision or overall. **Speed** = a 0–10 score for a 14 s phrase on the build the model runs on *right now* (the GPU build once its engine is installed — on macOS both engines are always GPU — else the CPU build; measured for both Cohere models and TinyASR (0.07 s on an Apple M5 CPU), estimated for Whisper); **Lightness** = 10 × 481 MB ÷ the model's download, capped at 10 (a fixed reference, Cohere Nano, the recommended model: adding a smaller model does not lower the others' scores); **Overall** = 0.6 × precision + 0.2 × speed + 0.2 × lightness, drawn as a circle. Estimates carry "≈". Colour bands: 8–10 spring, 6–8 seafoam, 4–6 lemon, below 4 pumpkin, explained by a legend under the list. The row also shows engine · size · languages · dictionary (✓ = bias prompt, "after" = replacement only), and its main action (Selected / Select / Download) is always visible; Delete appears on hover or focus. The facts live in `app/src/lib/modelScores.ts` (`FACTS`); turning an estimate into a measurement means editing that table and this rule.
20. **Language filter + model details (Models view)** — the list has a language filter that starts on the pinned dictation language and follows it when it changes (`auto` = all languages). Choosing another value updates scores and the offered download without changing dictation. Models that do not understand the language are hidden and counted; the selected model and a running download always stay listed. Clicking a card opens its details (one at a time): its languages with the filtered one highlighted, the languages of MIA's picker it does not understand, what the dictionary does with it, and the scores in full.
21. **TinyASR language packs** — `pt`, `es`, `it` are recognized by `en-es-it-pt`; `en`, `ru`, `uk` by `en-ru-uk` (never English from another pack). The crate gets the plain code only (`pt`, never `pt-BR`). With Automatic, tinylid picks among `pt`, `en`, `es`, `it` (never `ru` / `uk`, which are used only when picked: one short Portuguese word came out in Cyrillic) from the speech in the utterance, and that code is returned in `Transcript.language` (so cleanup uses pt-BR or English rules when it applies); no speech found means an empty transcript. Additional languages like Hindi require explicit download in Models of a pinned optional pack. Cache only the last optional pack. Delete removes all packs. An unknown code is refused with `Err("language not supported by TinyASR: <code>. …")`, and the UI disables it.
22. **TinyASR decoding** — full-context pass over the finished utterance (`Transcription`, beam 4), padded with 0.5 s of silence before and 0.3 s after (audio opening mid-speech decodes empty, upstream #107). An empty result is retried once with beam 1 (upstream #160, #165). Words are joined with spaces, except those marked `join`. A trailing ellipsis is dropped (short clips come back as "Sim..."). tinypar is not loaded.
23. **TinyASR dictionary bias** — the comma-separated bias list (`dictionary::build_bias_prompt`) is split into context phrases (`set_context_phrases`, default score).
24. **TinyASR resources** — CPU only (never reported as GPU), at most 4 threads, offered on every platform; needs neither a sidecar nor the ggml Silero VAD.
25. **Multi-file, gzipped models** — a model is installed only when **every** file is present at its pinned size; delete removes all of them and any partial file. A gzipped file is verified twice: the SHA-256 of the `.gz` as downloaded, then the SHA-256 and size of the unpacked file, published only if both match. A file already intact is not downloaded again, and one progress bar covers the whole download, never going back to zero.

---

## 4. Options & Defaults

Every user-facing parameter; the anti-hallucination settings are **fixed**, not options.

| Option | Type | Range / values | Default | Effect |
|---|---|---|---|---|
| Model | enum id | see registry below | `cohere-transcribe-2-nano` (`large-v3-turbo` where Cohere is not offered) | accuracy ↔ latency/RAM trade-off; warmed once |
| Language | code or auto | Automatic or one of 104 codes across all engines. |
| Backend | enum | `whisperServer` · `crispasr` (Cohere models) · `tinyAsr` (in process) · `whisperRs` (later) | `whisperServer` | warm sidecar (MVP default, cmake-free) vs in-process (later optimization); advanced/diagnostic |
| GPU engine | bool (gated) | on if installed + NVIDIA | off until downloaded | use CUDA build when present (≈7–10× faster). Cohere GPU engine: CrispASR CUDA 12.8 build (~800 MB, opt-in, NVIDIA only) |

**Model registry** (`stt_catalog.rs`, in catalog order; every file comes from Hugging Face):

| id | label | ~size | notes |
|---|---|---|---|
| `cohere-transcribe-2-nano` | Cohere Transcribe 2 Nano | ~481 MB | **Default, recommended.** Cohere family (CrispASR). Measured ~16× real time on CPU, ~45× on NVIDIA, ~50× on an Apple M5. 14 languages, no bias prompt. |
| `cohere-transcribe-2` | Cohere Transcribe 2 | ~2.2 GB | Cohere family. Most accurate; ~4.6× real time on CPU, ~30× with the Cohere GPU engine, ~20× on an Apple M5. 14 languages, no bias prompt. |
| `large-v3-turbo` | Large v3 Turbo | ~1.6 GB | The only Whisper model (ggml, `huggingface.co/ggerganov/whisper.cpp`). 100 languages, dictionary bias as initial prompt; faster with the CUDA engine. |
| `tinyasr` | TinyASR | ~68 MB | TinyASR family (in process, CPU only). Four gzipped files from `huggingface.co/TelegramMessenger/TinyASR` at a pinned revision. Six base languages plus 69 codes in 35 optional packs. Dictionary bias as context phrases. |

> **Why the default is Cohere Nano.** Toolzy is a one-shot file transcriber where "correctness over speed" rules, so it defaults to `large-v3` and a 20-second run is fine. MIA types at the cursor in real time, where the dominant cost is STT inference on the utterance. In the earlier local 200-clip test, the Nano has a lower pt-BR error rate than Large v3 Turbo (3.61 vs 3.90 words per 100), is a much smaller download (481 MiB vs 1600 MiB) and scores higher on speed, mostly on CPU. Cohere Transcribe 2 is more accurate (2.88) but 2207 MiB and slow on CPU. The trade-off: the Nano covers 14 languages and takes no dictionary bias; `large-v3-turbo` covers both. The **anti-hallucination policy is identical** in both apps; only the speed/accuracy default moves.

**Fixed (not user options)** — Silero VAD on, greedy/temperature 0, no temperature fallback ladder (whisper-server `temperature_inc=0.0`), and stateless per-utterance recognition (no cross-utterance context) — the equivalents of whisper-CLI's `--no-fallback` / `--max-context 0`, but enforced via the server's request fields, not those literal flags. A correct result never depends on the user knowing to enable them ([ADR-007](architecture.md#adr-007-on-demand-model-download--cpu-bundled--optional-cuda-engine), rules 7–8). The same fixed policy applies to Cohere (Silero VAD with the same tuning, greedy decoding, stateless requests). TinyASR uses its own Silero VAD (ONNX) and keeps no context between utterances; it decodes with beam 4 (rule 22).

The UI (onboarding + Hub settings) offers the model picker with each model's **size**, 0–10 scores (precision, speed on this PC, lightness, overall — rule 19), and a **download gate**: if the chosen model (or the Silero VAD model) isn't on disk, the user must download it once before selecting it. Downloading a model does not silently change the active model; a downloaded model becomes selectable, and the selected model applies to the next dictation. The engine re-checks existence defensively (rule 3).

---

## 5. Threading / Performance

Live dictation is latency-critical — the warm-model contract is the whole point of this spec.

- **Audio thread**: the cpal capture callback runs on its own real-time thread and only fills a ring buffer ([audio-capture.md](audio-capture.md)); **no STT in the callback**. An utterance's samples are handed to `transcribe_chunk` off that thread.
- **Warm model**: the model is loaded **once** by `warm_model` (during onboarding or on first hotkey arm) and kept resident in `SttState` ([ADR-004](architecture.md#adr-004-warmresident-stt-for-live-dictation)). This feature **does not** cold-spawn `whisper-cli` per utterance (the Toolzy behaviour); that eliminates the multi-second model-load tax on every push-to-talk.
- **Recognition off the UI/audio threads**: `transcribe_chunk` runs on a worker (spawned/blocking task), never on the cpal callback and never blocking the webview. The result is handed back to the dictation orchestrator, then to cleanup + injection.
- **Latency budget**: utterance-end → first injected char. The dominant cost is **STT inference** on the warm model; model load (the expensive part) is already paid. Everything else — VAD endpointing, deterministic cleanup, SendInject — is off the critical inference path and sub-100 ms. The model choice (rule 6 / §4) is the main lever; the CUDA engine (rule 10) is the other (≈7–10×).
- **Cancellation**: a release-to-cancel or timeout discards the in-flight utterance — the warm model is **not** killed (it's warm, not a child process), the in-flight `transcribe_chunk` result is dropped, and the HUD returns to Idle. This adapts Toolzy's `TranscribeState` "cancel" (which killed a child) into "discard the current utterance against the still-warm model" — see [dictation.md](dictation.md).
- **Resource use**: model RAM follows the loaded model's size (files of ≈68 MiB–2.2 GB; CPU vs CUDA build). Models and the CUDA engine are **lazy** — fetched only on the download gate, never bundled (CPU whisper.cpp build is the only bundled engine). One model is warm at a time; `unload` reclaims its RAM.

---

## 6. UI States

The STT engine has **two** surfaces. On the hot path it drives the **floating mic HUD** (white Blush pill, always-on-top) only for its **transcribing** phase; the surrounding listening/inserting states belong to the wider pipeline ([dictation.md](dictation.md), [tray-and-hud.md](tray-and-hud.md)). Its **lifecycle/management** (warm-up status, model picker, download/GPU gates) lives in the **Settings/Hub window** (Blush Playground) and **onboarding** ([settings.md](settings.md), [onboarding.md](onboarding.md), [design-system.md](design-system.md)).

```
HUD (live, this feature's slice):
  Listening(pulsing waveform) → Transcribing(spinner ← transcribe_chunk running)
        → Inserting(brief check) | Error(message)

Hub/onboarding (model lifecycle):
  Not downloaded → Downloading(progress) → Downloaded
        → Selected → Warming(spinner) → Warm(ready) | Error
  (+ optional) GPU: Not installed → Downloading → Installed
```

- **HUD** (while dictating): the **Transcribing** state shows the single pumpkin spinner over the white Blush pill (white, 2px charcoal outline) while `transcribe_chunk` runs; an engine error surfaces as the HUD **Error** state (not just a log). Keep the one-action-color discipline; click-through where possible.
- **Hub/onboarding**: model picker with each model's **size**; a clear **download gate** when missing (one-time "download once" prompt + streamed MB progress bar); a **warm-up** indicator (Warming → Warm/ready); and the optional **GPU engine** toggle gated on `gpu_engine_status` (NVIDIA present + installed). Empty/loading/error states per the design system.
- ≥40px hit targets; never rely on color alone (pair the listening accent with the waveform motion and the spinner with text).

---

## 7. Edge Cases

| Scenario | Expected behavior |
|---|---|
| Chosen model not downloaded | `Err("model not downloaded: <id>")` (no load); UI/onboarding shows the download gate ([onboarding.md](onboarding.md)) |
| Silero VAD model missing | `Err("model not downloaded: silero VAD")`; downloaded once on the model gate (reused from Toolzy) |
| Unknown model id | `Err("unknown model: <id>")` (no load) |
| `transcribe_chunk` before warm | `Err("no model warm")`; orchestrator warms first |
| Silence / VAD detects no speech | empty transcript (`Ok`), no injection, HUD → Idle — never hallucinated text (rule 9) |
| Download interrupted (offline/cancel) | `.part` discarded; `Err("download failed: …")`; no partial model/engine (rule 11) |
| NVIDIA driver absent | CUDA engine never offered (`gpu_present=false`); CPU build serves, transparently |
| CUDA engine installed but model is `large-v3-turbo` on a weak GPU | still runs; latency is the user's chosen trade-off (rule 6) |
| warm `whisper-server` fails to spawn / not reachable | surface `Err("whisper engine failed: …")`; if the user opted into `whisper-rs` and it fails to load, fall back to spawning `whisper-server` |
| Hotkey released mid-transcription | in-flight `transcribe_chunk` result discarded; warm model untouched; never inject stale text (§5, [dictation.md](dictation.md)) |
| Re-`warm_model` same model | no-op (already warm, rule 1) |
| Cohere model + a language outside its 14 | the option is disabled in the UI; a value set earlier (or by a per-app rule) makes `transcribe_chunk` return the "language not supported" error — never an empty paste |
| CrispASR engine folder deleted | Cohere models show as not downloaded; downloading again reinstalls the CPU engine (the GGUF is kept if its hash matches) |
| First Cohere warm-up on a Mac | Metal compiles its shaders once (~11–13 s on an M5) and caches them; later warm-ups take ~1 s |
| CPU without AVX2/FMA | the legacy CrispASR CPU build is installed |
| Cohere GPU engine with an NVIDIA driver too old for CUDA 12.8 | CrispASR falls back to CPU on its own; dictation still works, slower |
| Cohere 2B on CPU | works, ~4.6× real time (a 14 s phrase takes ~3 s); the GPU engine is recommended |
| Cohere auto-detect on very short speech | may pick the wrong language; pinning the dictation language is recommended |
| TinyASR + a language outside its 75 | disabled in the UI; a value set earlier (or by a per-app rule) returns the "language not supported by TinyASR" error |
| TinyASR returns nothing with beam search | one greedy retry (rule 22); still empty → nothing injected |
| TinyASR download interrupted between files | on an error the finished files stay and downloading again fetches only what is missing; on cancel they are removed |

---

## 8. Testing Checklist

- **Rust** (`cargo test`, no I/O — pure helpers only):
  - [ ] `stt_catalog::model_def` — known ids map to their registry file + HF URL + pinned SHA-256; unknown → `None` (moved from `stt.rs`).
  - [ ] `inference_fields` — **always** emits `temperature=0.0` + `temperature_inc=0.0` (fallback-ladder kill) + `language` (forced, or `auto` with the reply that names it), regardless of language/model; Silero VAD on and stateless per-utterance recognition supply the rest of the policy (rules 7–8).
  - [ ] `nvidia_present` / `find_file` — driver detection + locating the CUDA exe/DLLs in an extracted archive (lifted Toolzy tests).
  - [ ] each `Err(String)` path: unknown model, model-not-downloaded, VAD-not-downloaded, no-model-loaded.
  - [ ] warm-state transitions where pure: warm → re-warm same model is a no-op; warm different model reloads; `unload` → not-loaded.
  - [ ] `stt_catalog` — registry consistency, the four catalog models, recommended = Cohere Nano, language check, bias = every family but Cohere, Cohere offered only where a CrispASR build is pinned.
  - [ ] `crispasr` — asset pinning + per-system build choice (Metal, AVX2, legacy), server args incl. VAD tuning, request fields never carry a prompt, `parse_text` turns line breaks into spaces, health URL/timeouts.
  - [ ] `tinyasr_engine` — language → pack routing, silence padding, bias phrases, word joining, greedy retry; `tinyasr_really_transcribes` (ignored; `MIA_TINYASR_DIR` with the four unpacked files, macOS `say` voices).
  - [ ] `model_files` — installed only with every file, delete removes leftovers, gzip published only when it matches the pin.
  - [ ] `stt` — `pick_crisp_exe` prefers CUDA, `copy_engine_files` installs exe + shared libraries only, a Cohere model needs the engine to count as downloaded.
- **Manual / runtime** (needs mic, a downloaded model, and a real focused app):
  - [ ] happy path: hotkey → speak → text appears at cursor (pt-BR **and** English).
  - [ ] warm model: second utterance shows **no** model-reload delay (warm, not cold).
  - [ ] HUD reflects the **Transcribing** state (spinner) and surfaces engine errors.
  - [ ] auto-detect: Portuguese speech stays Portuguese, and the ums and the spoken punctuation go in both first-class languages, the same as with that language forced.
  - [ ] model download gate shows progress; interrupting leaves no partial model.
  - [ ] CUDA engine: with NVIDIA + engine installed, a `large-v3-turbo` utterance is markedly faster than CPU; without NVIDIA, CPU serves transparently.
  - [ ] silence / no-speech press → nothing injected (no hallucinated text).
  - [ ] Cohere Nano and 2B dictation in pt-BR and English.
  - [ ] TinyASR: download (one bar, 0→100), dictate in pt-BR and English with Automatic and pinned, delete.
  - [ ] unsupported languages are disabled in the UI for a Cohere model, and a forced one returns the error.
  - [ ] macOS: downloading a Cohere model installs `crispasr` + `libc2pa_c.dylib`; the engine pill says GPU and no "CPU only" pill shows.
  - [ ] Cohere GPU engine download, then re-warm uses the CUDA build.
  - [ ] Models view filter + details (rule 20): with Portuguese all models show; with Russian the Cohere models are hidden unless selected; clicking a card toggles its details without triggering Select / Download / Delete.
  - [ ] Models view scores (rule 19): Hindi shows TinyASR 9.0 and Turbo 7.0, Portuguese shows 9.3 and 9.6, Automatic shows dashes; Cohere Nano and TinyASR show lightness 10; installing a GPU engine raises that family's speed (and overall) score; estimated scores show "≈"; the legend lists the four bands and the 60/20/20 weights.

---

## 9. Out of Scope (this version)

- **Streaming live partials** (text appearing word-by-word as you speak) — v1 transcribes a whole endpointed utterance; partial-as-you-speak streaming is **Phase 5 / Backlog** ([../ROADMAP.md](../ROADMAP.md)).
- **GPU keep-warm sub-second latency tuning** — the CUDA engine is shipped, but squeezing sub-second end-to-end via persistent GPU context is a backlog optimization.
- **File / batch transcription** — recognizing an existing media file (with ffmpeg preprocessing, file output, and a per-run progress bar) is a deferred **Phase 5** feature. It would reuse the old cold-file shape (`preprocess_to_wav`, `run_whisper`, `transcript_output_path`, `transcribe_audio`) while sharing MIA's current model registry, download integrity checks, and anti-hallucination policy. Not on the live path.
- **Translation into Portuguese / non-English targets** — Whisper's `translate` task is English-only; faithful X→pt needs a separate MT engine (license-incompatible options aside). Dictation transcribes the spoken language; it does not translate.
- **Non-NVIDIA GPU** (AMD/Intel via Vulkan) — only the NVIDIA CUDA engine is offered; CPU serves everyone else.
- **Speaker diarization** ("who spoke when") — single-speaker dictation only.
- **macOS / Linux engine builds** — Windows x64 only for v1 ([ADR-011](architecture.md#adr-011-windows-only-v1-deliberate)); deferred.
- **Cohere on Intel Macs** — MIA itself is built for Apple Silicon only ([ADR-012](architecture.md#adr-012-cohere-transcribe-2-via-a-crispasr-sidecar-second-stt-engine)).
- **TinyASR** — the streaming `Session`, the tinypar paragraph model and any GPU build.
- **Vulkan / AMD for Cohere** — the Cohere GPU engine is the NVIDIA CUDA build only.
- **`el` / `vi` in the picker** — Cohere supports them, but they are not yet in MIA's language picker.
- **`--transcript-mode clean`** — Cohere output stays verbatim; cleanup is MIA's job ([Rule 18](#3-business-rules)).
- **Dictionary bias for Cohere** — the model has no prompt input, so no bias prompt is built for it.

### Language evidence (2026-12-31)

- [Cohere Nano](https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano) and [2B](https://huggingface.co/CohereLabs/cohere-transcribe-2.0) share 14 languages, including Greek and Vietnamese. Neither supports Hindi.
- [Turbo language tokens](https://huggingface.co/openai/whisper-large-v3-turbo/blob/main/generation_config.json) total 100, including Cantonese. Token support does not guarantee useful recognition.
- [TinyASR files](https://huggingface.co/TelegramMessenger/TinyASR/tree/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models) contain aliases and repeated languages. Count user choices, including two Kurdish and two Norwegian varieties, once each. Prefer standalone Bengali and Persian. Plain zh selects simplified Chinese, uz selects Latin and sr selects Cyrillic. Never fetch all packs at startup.
- [Telegram comparison](https://dkaraush.github.io/tinyasr/benchmark.html) supplies the static snapshot in benchmarks.ts. Use FLEURS for 69 codes and Common Voice 17 for sq, tk, tt and ba. WER counts word edits and CER counts character edits per 100 reference units. The figures are benchmark references, not measurements on local quantizations. Compare within a language. Check that switching language updates the overall score too.

## MIA Dev · model comparison

Dev comparison keeps an independent warm runtime for each selected model.
Additional runtimes load on first use and are released on selection changes,
deletion or exit. Models must be downloaded explicitly. No recording is uploaded.
With no extra model, preserve ordinary unlabeled dictation.
