# Architecture & Decision Records

> **Status**: Phases 0/1/3 code-complete and validated on Windows; Phase 4 (polish & distribution — signed auto-update + on-demand CUDA + release pipeline) done with signed releases live; Phase 2 (AI) descoped by product decision; ADRs accepted
> **Last updated**: 2026-12-08
> **Environment**: desktop (Windows, native)
> Cross-cutting design + the rationale (ADRs) behind the big choices. Feature-level contracts
> live in sibling specs (see the [file list](#cross-references)); start new ones from
> [`_template.md`](_template.md).

MIA is a **free, open-source, privacy-first, local** voice-to-text **dictation** app for
**Windows**. Press a global hotkey (push-to-talk), speak, and MIA types polished text at the
cursor in whatever app is focused. Everything runs on the user's machine — no cloud, no
account, no server, voice never leaves the device. It is an open-source answer to
[Wispr Flow](https://wisprflow.ai), with the key difference that MIA is **fully offline/local**.
This document records the system shape and the decisions (ADRs) that pin it down.

---

## 1. System shape

MIA is a **native desktop application** (Tauri 2). One app: a thin Svelte webview for
settings/onboarding/HUD over a Rust engine that does all of the dictation work. The Rust core
(`app/src-tauri`) is the **engine**; the Svelte UI (`app/src`) is a **thin webview** that holds
no dictation logic and only calls typed `invoke()` wrappers (one per command group in
`app/src/lib/*.ts`).

```
              ┌──────────────────────────────────────────┐
              │        app/src  (Svelte 5 + Vite + TS)    │  ← thin webview UI
              │  Settings/Hub · Onboarding ·               │    (WebView2)
              │  Floating mic HUD (Blush — white outlined  │
              │    pill) — one Blush language both surfaces│
              │  Hub.svelte = sidebar + per-view shell      │
              │    (lib/components/views/)                  │
              │  components → lib/*.ts invoke() wrappers    │
              └─────────────────────┬──────────────────────┘
                                    │ invoke() (IPC)  ·  Result<T, String>
              ┌─────────────────────▼──────────────────────┐
              │       app/src-tauri  (Rust) — THE ENGINE     │
              │   #[tauri::command]s · audio · VAD · STT ·    │
              │   cleanup · injection · hotkey · tray         │
              └───┬───────────────────────────────────┬─────┘
       in-process │                                   │ system / OS-level
   ┌──────────────▼───────────────────┐   ┌───────────▼───────────────────────┐
   │ resident / loaded:                 │   │ OS interaction:                    │
   │  • cpal            (16 kHz mic)    │   │  • enigo / SendInput  (inject text)│
   │  • whisper-server  (WARM STT,      │   │  • arboard            (clipboard)  │
   │      MVP default · sidecar)        │   │  • tauri-plugin-global-shortcut    │
   │    └ or whisper-rs in-process      │   │      (global PTT hotkey)           │
   │        (later optimization)        │   │  • Tauri tray-icon feature (tray)  │
   │  • Silero VAD      (endpointing)   │   │                                    │
   │  ⛔ llama.cpp (Phase 2 LLM) DESCOPED│   │                                    │
   └────────────────────────────────────┘   └────────────────────────────────────┘
   ⛔ Phase 2 local-LLM was reverted/descoped — no llama dep in Cargo.toml.
```

**The latency-critical seam** is the warm STT (see [ADR-004](#adr-004-warmresident-stt-for-live-dictation)):
the model is loaded **once** and stays resident, so dictation never pays a cold model-load per
utterance. The UI/IPC seam is the set of Rust **commands**; the UI renders controls and calls a
typed wrapper, owning no dictation logic.

**Outbound network.** The default dictation path is **fully offline**. The **only** outbound
network use is (1) the **on-demand model download** from Hugging Face (speech model and Silero
weights) and of the engines from GitHub Releases (CrispASR, optional NVIDIA CUDA), Rust-side and user-initiated; and (2) the **updater's
startup version check** against GitHub Releases ([ADR-009](#adr-009-distribution--signed-in-app-auto-update)).
Voice audio and transcripts never leave the machine.

---

## ADRs

### ADR-001: Native, on-device, privacy-first
**Status:** Accepted · 2026-05-28

**Context.** Dictation means a microphone is always one hotkey away from recording the user's
voice. Cloud dictation tools (e.g. Wispr Flow) stream audio to a server and require an account.
For a tool that sits resident in the system tray and listens on demand, trust is the product:
the user must *know* their voice never leaves the machine.

**Decision.** Do **all** work — audio capture, VAD, STT, cleanup, text injection — **natively
on the user's machine**. No cloud, no account, no server, no telemetry. Voice audio and
transcripts never cross the network. The app is usable airplane-mode after the one-time model
download.

**Consequences.**
- ✅ Strong privacy by construction — there is no server to leak, subpoena, or breach.
- ✅ Zero per-use cost and no rate limits; works offline.
- ✅ Native latency (in-process STT) instead of network round-trips.
- ⚠️ STT quality/speed is bounded by the user's CPU/GPU, not a datacenter; mitigated by the
  optional CUDA engine ([ADR-007](#adr-007-on-demand-model-download--cpu-bundled--optional-cuda-engine)).
- ⚠️ Per-OS native builds + a Rust toolchain; models are large and must be fetched on demand.

### ADR-002: Tauri 2 (Rust engine) + Svelte 5 + Vite + Tailwind v4 UI
**Status:** Accepted · 2026-05-28

**Context.** The app needs a small footprint, a native Rust core for the latency-sensitive
audio/STT pipeline, and a lightweight UI surface for settings, onboarding, and a floating HUD.

**Decision.** Single desktop app: **Tauri 2** (Rust) for the core; **Svelte 5 (runes) +
TypeScript (strict) + Vite + Tailwind CSS v4** for the UI rendered in the OS **WebView2**.
Tooling/package manager is **Bun** (dev + build only — the shipped app uses WebView2, not Bun);
**pnpm** is the documented fallback for Windows/native-module edge cases. Tailwind tokens live
in a single `@theme` block (see [design-system.md](design-system.md)).

**Consequences.**
- ✅ Small installers (OS WebView2, not Electron); the Rust core does the heavy lifting.
- ✅ Svelte 5 runes give a reactive UI with minimal runtime; Vite is the natural Tauri front-end.
- ✅ Bun is fast for dev/build; the shipped binary carries no Bun runtime.
- ⚠️ UI logic is constrained to `invoke()` calls — by design, the dictation engine lives in Rust.
- ⚠️ WebView2 is a Windows runtime dependency (present on modern Windows; the bootstrapper
  installs it if missing).

### ADR-003: Whisper (whisper.cpp) as the STT engine
**Status:** Accepted · 2026-05-28

**Context.** MIA's first-class languages are **pt-BR (Brazilian Portuguese)** and **English**,
with broad coverage beyond. The engine must be local, MIT-clean, and faithful for pt-BR.

**Decision.** Use **OpenAI Whisper via whisper.cpp** as the STT engine. Whisper covers ~99
languages, is MIT-licensed (engine and model weights), and transcribes **pt-BR** faithfully.

**Why not Parakeet / Canary (NVIDIA).** They are faster and lead in English, but per NVIDIA's
own model cards they are trained on **European** Portuguese — weaker pt-BR — and Parakeet is
ASR-only. For faithful pt-BR plus integration simplicity, Whisper wins.

**Relation to Toolzy.** This continues the engine choice of **Toolzy's ADR-010** (Whisper
chosen for the same pt-BR fidelity reason). MIA reuses Toolzy's
`app/src-tauri/src/transcription.rs` — the `MODELS` registry, `model_url`/`model_filename`, the
on-demand Hugging Face download, the `detected_language`/`parse_whisper_progress` parsers, and
the anti-hallucination arg builder. The **divergence**: Toolzy runs a cold `whisper-cli` sidecar
per file; MIA runs a **warm/resident** model for live dictation
([ADR-004](#adr-004-warmresident-stt-for-live-dictation)). See [speech-to-text.md](speech-to-text.md)
for the active model registry/download/GPU contract.

**Consequences.**
- ✅ Faithful pt-BR + English + ~99 languages; MIT-clean engine and weights.
- ✅ Reuses Toolzy's proven model registry, download, and parser code.
- ⚠️ Whisper's failure mode is **hallucination** (inventing/looping text over silence/noise);
  fixed anti-hallucination defaults are mandatory ([ADR-007](#adr-007-on-demand-model-download--cpu-bundled--optional-cuda-engine)).

**Amendment (2026-12-08).** Whisper stays the default engine. Cohere Transcribe 2 is offered as an
optional second engine through a CrispASR sidecar — see [ADR-012](#adr-012-cohere-transcribe-2-via-a-crispasr-sidecar-second-stt-engine).

**Amendment (2026-12-31).** The default model is now Cohere Transcribe 2 Nano. The only Whisper model
MIA offers is Large v3 Turbo; Whisper remains the engine for ~99 languages.

### ADR-004: Warm/resident STT for live dictation
**Status:** Accepted · 2026-05-28

**Context.** Dictation is **interactive**: the user expects text to appear within a beat of
releasing the hotkey. The dominant cost in a naive Whisper invocation is **loading the model
into memory** (hundreds of ms to several seconds for larger models). Toolzy spawns a fresh
`whisper-cli` process per file and pays that load every time — fine for a one-shot file
transcription, **fatal** for repeated short utterances. This is the single latency-critical
divergence from Toolzy, and the hardest part of the system.

**Decision.** Keep the STT model **resident (warm)**: load it **once** and reuse it for every
utterance. Two backends sit behind one internal `SttBackend` trait, runtime-selected:

- **MVP default — `whisper-server` sidecar.** whisper.cpp's bundled HTTP server runs as a local
  sidecar with the model loaded **once**; MIA POSTs captured PCM/WAV to `127.0.0.1` and reads the
  text back. It needs **no C++/cmake build** — a prebuilt binary is fetched (reusing Toolzy's
  `fetch-binaries.mjs` pattern), so it builds out of the box on the reference machine (which has
  no cmake) and still satisfies the warm requirement: each utterance pays **inference only**, not
  a model reload. The localhost HTTP hop is negligible for short dictation utterances.
- **Optimization — `whisper-rs` in-process.** The whisper.cpp model linked directly into MIA's
  process, so each utterance is pure inference with **zero IPC hop** — the lowest-latency option.
  Deferred because `whisper-rs` builds whisper.cpp via **cmake** (absent on the reference machine;
  the CUDA variant also needs the CUDA toolkit). Enabled later behind the same trait once the
  C++/cmake chain is set up.

> **Revised 2026-05-28** from the original "in-process default" after the build-toolchain audit
> found **cmake absent**. The `SttBackend` trait makes the default a swap, not a rewrite, so the
> in-process optimization can land later without touching the dictation pipeline.

The warm model has an explicit **lifecycle**:
- **load** — on first dictation (or eagerly after onboarding's model-download gate); reports
  progress to the UI via a Tauri `Channel`.
- **resident** — held in a Tauri managed `State` (e.g. behind a `Mutex`/`OnceCell`); subsequent
  utterances skip loading entirely.
- **swap** — changing model or engine (CPU↔CUDA) tears down and reloads; the UI shows a brief
  "loading model" state.
- **unload** — optionally evicted on an idle timer or low-memory signal to free ~0.5–3 GB RAM,
  then lazily reloaded on the next hotkey press.

Anti-hallucination defaults still apply on every utterance (Silero VAD + greedy decoding with the
temperature-fallback ladder disabled + stateless, independent `/inference` calls that carry no
cross-utterance context; see [ADR-007](#adr-007-on-demand-model-download--cpu-bundled--optional-cuda-engine)).

**Consequences.**
- ✅ **Sub-utterance latency** — repeated dictations pay inference only, not model load.
- ✅ `whisper-rs` in-process is the lowest-latency option (no IPC/HTTP hop, no WAV round-trip).
- ✅ The `whisper-server` sidecar is the cmake-free **MVP default** — a prebuilt binary (Toolzy
  fetch pattern), no C++ build; the shared trait makes swapping in `whisper-rs` later additive.
- ⚠️ A resident model holds significant **RAM** for the app's lifetime — hence the
  unload-on-idle option and a sensible default model size.
- ⚠️ In-process inference must run **off the UI/command path** on a dedicated worker so audio
  capture and the HUD stay responsive (see [Threading](#threading-audio-thread-vs-command-execution)).
- ⚠️ `whisper-rs` links whisper.cpp at build time (and per-GPU-variant); the `whisper-server`
  fallback exists precisely for when that link is impractical.

See [speech-to-text.md](speech-to-text.md) and [dictation.md](dictation.md).

### ADR-005: System-wide text injection on Windows
**Status:** Accepted · 2026-05-28

**Context.** MIA must type the recognized text into **whatever app is focused** — a browser,
an editor, a chat box — with no integration per target app. The text is arbitrary Unicode
(pt-BR accents, em-dashes, emoji) and ranges from a few words to long paragraphs. This is the
other novel/hard part of the system, and it is Windows-specific.

**Decision.** Inject text via a Rust **trait** with a **runtime-selected backend**, default
plus fallback:

1. **Default — `enigo` `SendInput` Unicode keystrokes.** Synthesize keystrokes carrying the
   actual Unicode scalar (`KEYEVENTF_UNICODE`), independent of the user's keyboard layout. This
   behaves like real typing, lands at the caret, and works in the vast majority of apps.
2. **Fallback — `arboard` clipboard + simulated `Ctrl+V`** for long text. For large blocks,
   keystroke-by-keystroke injection is slow and can drop characters under load; instead place
   the text on the clipboard and synthesize a paste. Crucially, **save the user's existing
   clipboard before, and restore it after** — the user's clipboard must be left exactly as it
   was. A heuristic (text length / target-app quirks) selects this path.

The chosen backend is decided at runtime; pure arg/decision helpers carry `#[cfg(test)]` cargo
tests.

**Known limitation — UAC / integrity levels.** Synthetic input from a normal-integrity process
**cannot reach higher-integrity (elevated / UAC) windows** (UIPI). If the focused window is an
elevated app, injection silently fails unless MIA itself is elevated. MIA runs unelevated by
default (least privilege); this is surfaced to the user rather than worked around, and running
MIA elevated is an explicit opt-in.

**Consequences.**
- ✅ Works system-wide with **no per-app integration** — any focused text field receives text.
- ✅ `SendInput` Unicode is layout-independent and handles pt-BR accents/emoji correctly.
- ✅ The clipboard fallback makes long paragraphs fast and lossless; save/restore keeps the
  user's clipboard untouched.
- ⚠️ Cannot type into elevated windows unless MIA is elevated (UIPI) — documented, not hidden.
- ⚠️ Clipboard paste depends on the target honoring `Ctrl+V`; the trait lets us add per-app
  rules later.
- ⚠️ Some apps debounce/throttle synthetic input; the length heuristic and the clipboard path
  mitigate dropped characters.

See [text-injection.md](text-injection.md).

### ADR-006: Result<T, String> error model across the Rust ↔ UI IPC
**Status:** Accepted · 2026-05-28

**Context.** A panic across the Tauri IPC boundary is unrecoverable and opaque to the UI. The
engine has many fallible steps (no mic, model not downloaded, injection blocked) that the UI
must present clearly.

**Decision.** Every `#[tauri::command]` returns **`Result<T, String>`**: an `Ok` payload, or a
short user-presentable `Err` message. No panics cross the boundary; `invoke()` rejects on `Err`
and the UI shows the message.

**Consequences.**
- ✅ Predictable, presentable failure surface; trivial to display in the HUD/Hub.
- ✅ Engine code uses `?`/`map_err` to funnel errors to a string at the command edge.
- ⚠️ Less structured than a typed error enum — acceptable for a single-app UI; revisit if the
  UI needs to branch on error *kind* (e.g. "mic missing" vs "model missing").

### ADR-007: On-demand model download + CPU bundled + optional CUDA engine
**Status:** Accepted · 2026-05-28

**Context.** Whisper model weights are far too large to bundle in the installer, and not every
user has an NVIDIA GPU. Whisper's hallucination failure mode (inventing/looping text over
silence or noise) must be suppressed by default.

**Decision.** Bundle a small **CPU** whisper build for an out-of-the-box experience; download
larger models **on demand** from **Hugging Face** to the app-data dir (with a `.part` →
final-name rename on completion). Offer an **optional NVIDIA CUDA engine** downloaded on demand
(**~7–10× faster**), detected via `nvcuda.dll`. CPU stays the bundled default/fallback. The
**anti-hallucination defaults are fixed and always on**: **Silero VAD** (only detected speech
reaches Whisper) + **greedy decoding with the temperature-fallback ladder disabled** (each
`/inference` request to `whisper-server` uses `temperature = 0` and `temperature_inc = 0`, which
turns off whisper's temperature-fallback ladder — the server-side equivalent of `whisper-cli`'s
`--no-fallback`) + **no previous-text conditioning** (each `/inference` call is independent and
stateless, so no transcript from a prior utterance is fed forward — the server-side equivalent of
`--max-context 0`). The literal `--no-fallback` / `--max-context 0` flags are `whisper-cli` flags
and are neither used nor needed with the `whisper-server` sidecar.

**Amendment (2026-12-31).** The bundled CPU `whisper-server` build stays, for Large v3 Turbo, the only
Whisper model offered. The default model (Cohere Transcribe 2 Nano) downloads its own engine
([ADR-012](#adr-012-cohere-transcribe-2-via-a-crispasr-sidecar-second-stt-engine)).

**Relation to Toolzy.** This **lifts Toolzy's ADR-010** transcription machinery
(`transcription.rs`): the `MODELS` registry, `model_url`/`model_filename`, the `ureq` HF
download with `.part` rename, the Silero VAD constants, the anti-hallucination `whisper_args`
builder, the progress `Channel`, cancel-via-managed-`State`, and the CUDA detect
(`nvcuda.dll`)/download/extract flow. The **adaptation**: MIA feeds the warm model from **cpal
mic capture** ([audio-capture.md](audio-capture.md)) instead of a file preprocessed by ffmpeg.

**Consequences.**
- ✅ Small installer; users pick the fidelity/speed they need; faithful, hallucination-resistant
  transcripts by default.
- ✅ Reuses Toolzy's registry/URL/arg builders (pure → `cargo test`) and the CUDA engine path.
- ✅ Optional CUDA engine gives a large speedup for NVIDIA users without affecting the CPU
  default.
- ⚠️ Outbound network for the one-time model/engine download (weights only — never audio),
  Rust-side via `ureq`, user-initiated behind an onboarding **download gate**
  ([onboarding.md](onboarding.md)).
- ⚠️ The `whisper-server` sidecar ships as `whisper-server.exe` + its sibling `ggml`/`whisper`
  DLLs on Windows. `app/scripts/fetch-binaries.mjs` (Toolzy's `fetchExeWithDlls` pattern) fetches
  the prebuilt `whisper-server.exe` and DLLs into `app/src-tauri/binaries/`, and
  `tauri.conf.json` → `bundle.resources` ships them inside the installer. (The future `whisper-rs`
  in-process backend would instead link whisper.cpp at build time — see ADR-004.)

See [speech-to-text.md](speech-to-text.md).

### ADR-008: Hybrid text intelligence — deterministic cleanup (Phase 1) + optional local LLM (Phase 2)
**Status:** Accepted · 2026-05-28

**Context.** Raw Whisper output contains filler words (um/uh/é/tipo/né), spoken punctuation
("nova linha", "ponto", "vírgula"), stutters/repeats, and inconsistent casing. Users also want
voice *editing* ("delete that sentence", "make it formal") — but an LLM in the hot path adds
latency and can rewrite faithfully-dictated text in unwanted ways.

**Decision.** **Two-tier, fidelity-safe by default.**
- **Phase 1 (always on) — deterministic, rule-based cleanup**: a pure Rust module — filler-word
  stoplist, spoken-punctuation substitution, stutter/repeat collapse, whitespace normalization,
  and a sentence-case/capitalization fixer. No model, no latency, fully testable
  ([text-cleanup.md](text-cleanup.md)).
- **Phase 2 (optional) — small local LLM via llama.cpp**: Qwen2.5-3B-Instruct or
  Llama-3.2-3B-Instruct at **Q4_K_M** (~1.5–2 GB RAM) for **Command Mode** (voice editing) and
  an opt-in **"Polish"** action, using **GBNF / JSON-schema constrained decoding** for reliable
  command parsing. Gated behind a **cheap intent check** so average latency stays near Phase 1
  ([ai-commands.md](ai-commands.md)).

**Consequences.**
- ✅ The default path is **faithful, not creative**, and pays no LLM latency.
- ✅ Intelligence is opt-in and available locally — still no cloud.
- ✅ Constrained decoding makes command parsing reliable instead of free-text-fragile.
- ⚠️ A second large local model (the LLM) adds RAM/download cost — gated and optional.
- ⚠️ The intent router must be cheap and accurate enough that Phase 2 doesn't regress Phase 1
  latency for ordinary dictation.

### ADR-009: Distribution & signed in-app auto-update
**Status:** Accepted · 2026-05-28

**Context.** A desktop app distributed outside an app store still needs a safe way to ship fixes
without users re-downloading installers.

**Decision.** Ship via **GitHub Releases** and bundle **`tauri-plugin-updater`**. On launch the
app checks a `latest.json` on GitHub; release artifacts are **minisign-signed** in CI and
verified against the embedded public key before installing. A failed/offline check is swallowed
(never throws to the UI).

**Consequences.**
- ✅ One-click signed updates; the signature check rejects tampered artifacts.
- ⚠️ The signing key must stay secret — losing it breaks the update chain for installed apps.
- ⚠️ One outbound request to GitHub at startup (a version check — no audio, no file contents);
  this is one of the only two outbound uses in the app.

### ADR-010: Licensing — MIT app, permissive deps only
**Status:** Accepted · 2026-05-28

**Context.** MIA is open-source and must stay legally clean to distribute freely.

**Decision.** The app is **MIT**. Use **permissive dependencies only** and **never bundle
AGPL**. The core stack is permissive: whisper.cpp (MIT), Whisper model weights (MIT), Silero VAD
(MIT), and cpal / enigo / arboard (permissive), plus `tauri-plugin-global-shortcut` (the global
PTT hotkey) and Tauri's built-in **tray-icon feature** (the system tray) — both permissive,
shipped under the Tauri umbrella. Native engines run
in-process (statically/dynamically linked permissive code) or as separate-process sidecars.
Vendored source keeps its own license file: **TinyASR** (© its authors, Apache-2.0) in
`app/src-tauri/vendor/tinyasr/` ([ADR-013](#adr-013-tinyasr-in-process-third-stt-engine)); only the
Apache-2.0 code is used, never the GPL release on crates.io.

**Consequences.**
- ✅ MIA can be distributed freely with no copyleft contamination.
- ✅ Mirrors Toolzy's licensing discipline (its ADR-005) — permissive-only, never AGPL.
- ⚠️ Some otherwise-attractive components (AGPL) are off-limits and must be replaced with
  permissive equivalents.

### ADR-011: Windows-only v1 (deliberate)
**Status:** Accepted · 2026-05-28

**Context.** System-wide text injection and global hotkeys are deeply OS-specific. Windows
offers the simplest injection story (`SendInput`) and is the owner's platform. macOS requires
Accessibility/TCC permission prompts and a different injection API; Linux Wayland actively
restricts synthetic input.

**Decision.** Target **Windows x64 only for v1**, deliberately. Defer macOS (Accessibility/TCC)
and Linux (Wayland injection) to the backlog. The injection trait ([ADR-005](#adr-005-system-wide-text-injection-on-windows))
keeps the door open for future per-OS backends without restructuring the engine.

**Consequences.**
- ✅ One platform → the simplest injection path (`SendInput`), one capture stack, one CI target;
  ships sooner and works reliably.
- ✅ The injection/hotkey traits localize the OS-specific code, so adding a backend later is
  additive.
- ⚠️ No macOS/Linux in v1 — explicitly out of scope, tracked in [ROADMAP.md](../ROADMAP.md)
  Phase 5 / Backlog.

**Amendment (2026-10-31).** A community port added **experimental macOS (Apple Silicon)**
support, and releases now ship a `.dmg` beside the Windows installer. Windows stays the
primary, fully supported platform; macOS gaps (no notarization, Accessibility/TCC grants that
reset on ad-hoc-signed updates) are tracked in the ROADMAP. Linux remains out of scope.

### ADR-012: Cohere Transcribe 2 via a CrispASR sidecar (second STT engine)
**Status:** Accepted · 2026-12-08

**Context.** Cohere released **Transcribe 2** (2B) and **Transcribe 2 Nano** with open weights under
**Apache-2.0**. In Cohere's published benchmarks both have a lower word error rate than Whisper
large-v3, and the Nano is about the size of Whisper `small`. whisper.cpp cannot run them (a different
architecture). **CrispASR** (MIT) is a ggml-based ASR runtime with a `cohere_v2` backend, prebuilt
Windows x64 binaries (CPU and a self-contained CUDA build), and an HTTP server whose `POST /inference`
mirrors whisper-server's.

**Decision.** Offer Cohere Transcribe 2 as an **optional second engine**; Whisper stays the default.
- **Same warm shape ([ADR-004](#adr-004-warmresident-stt-for-live-dictation)).** CrispASR runs as a
  resident localhost sidecar (`--server --backend cohere_v2 -m <gguf>`), loaded once; each utterance is
  an in-memory WAV POST ([ADR-001](#adr-001-native-on-device-privacy-first)). Readiness is
  `GET /health` = 200 (it answers 503 while the model loads).
- **Same anti-hallucination gate ([ADR-007](#adr-007-on-demand-model-download--cpu-bundled--optional-cuda-engine)).**
  The same Silero VAD file is passed (`--vad --vad-model`, 2000 ms minimum silence, 400 ms pad);
  decoding is greedy (cohere_v2's only mode); requests are stateless; `--transcript-mode verbatim`
  keeps the transcript faithful and leaves filler removal to MIA's deterministic cleanup
  ([ADR-008](#adr-008-hybrid-text-intelligence--deterministic-cleanup-phase-1--optional-local-llm-phase-2)).
- **On demand, pinned, verified.** Nothing is bundled. Downloading a Cohere model also fetches the
  CrispASR **CPU** build (~10 MB; the AVX2+FMA build, or the legacy build on older CPUs) from the pinned
  **v0.8.57** release, SHA-256 checked. On NVIDIA, a separate **Cohere GPU engine** button fetches the
  self-contained CUDA 12.8 build (~800 MB), preferred once installed.
- **Capabilities are explicit.** The registry (`stt_catalog.rs`) tags every model with its family.
  Cohere understands **14 languages** (ar, de, el, en, es, fr, it, ja, ko, nl, pl, pt, vi, zh); any
  other code makes it return an empty transcript with HTTP 200, so the engine refuses it before the
  request and the UI disables the other languages while a Cohere model is active. Cohere ignores an
  initial prompt, so **no bias is sent to Cohere** (Whisper takes it as a prompt, TinyASR as context
  phrases — [ADR-013](#adr-013-tinyasr-in-process-third-stt-engine)); the post-transcript replacement
  applies to every model.
- **Windows first; macOS since 2026-12-27.** On Apple Silicon the pinned `macos-arm64` build (~19 MB,
  same v0.8.57 release, Metal shaders embedded) is the only one needed: it is already the GPU build.

**Why not a Rust port / in-process.** The only Rust port (`cohere_transcribe_rs`) needs libtorch or
MLX, has no Windows/GGUF path, and its v2 support is unpublished. CrispASR's prebuilt server fits the
existing sidecar machinery with no new crate and no build toolchain.

**Amendment (2026-12-31).** Cohere Transcribe 2 Nano is now the default and recommended model, so
"Whisper stays the default" above no longer holds. Where no CrispASR build is pinned, the default is
Whisper Large v3 Turbo.

**Consequences.**
- ✅ Better accuracy for the same footprint. Measured on a Ryzen 7 5700X3D + RTX 4070 SUPER with
  pt-BR and English speech: the Nano transcribes ~16× faster than real time on CPU (~45× on GPU); the
  2B ~4.6× on CPU and ~30× on GPU. On an Apple M5 (Metal, 15.8 s of synthetic pt-BR speech): ~50× for
  the Nano and ~20× for the 2B.
- ✅ Whisper stays the default and the fallback; nothing changes for users who never pick Cohere.
- ✅ Licenses stay permissive: CrispASR MIT, Cohere weights Apache-2.0, ggml MIT, OpenBLAS BSD
  ([ADR-010](#adr-010-licensing--mit-app-permissive-deps-only)); nothing is added to the installer.
- ⚠️ A second third-party runtime to pin and update (version + SHA-256 in `crispasr.rs`).
- ⚠️ Fewer languages (14) and weaker auto-detection under ~4 s of speech; pinning a language helps.
- ⚠️ The dictionary cannot bias Cohere's recognition; users add the model's spellings as spoken
  variants instead.
- ⚠️ The 2B model is slow on CPU; it is meant for the Cohere GPU engine (or a Mac).
- ⚠️ The first Cohere load on a Mac takes ~11–13 s while Metal compiles its shaders; they are cached.

### ADR-013: TinyASR in process (third STT engine)
**Status:** Accepted · 2026-12-31

**Context.** **TinyASR** (Apache-2.0) is a dependency-free Rust library with quantized INT4 recognizers
of ~30–38 MB per language pack, its own language identifier (tinylid) and Silero VAD. It fits where
Whisper `small` is too big a download or too slow on an older CPU. It gives up accuracy for that.

**Decision.** Offer TinyASR as an **optional engine** (`tinyasr` in the catalog); Whisper stays the
default.
- **Vendored, linked in.** The reviewed source is copied to `app/src-tauri/vendor/tinyasr/`
  (commit and local changes in its `VENDORED.md`) and used as a path dependency: a git dependency
  would clone gigabytes of models, and the `tinyasr` 0.1.0 on crates.io is GPL
  ([ADR-010](#adr-010-licensing--mit-app-permissive-deps-only)). It alone is built with `opt-level = 3`.
- **No sidecar.** `tinyasr_engine.rs` keeps the models in MIA's memory, warm
  ([ADR-004](#adr-004-warmresident-stt-for-live-dictation)); audio is passed as a slice
  ([ADR-001](#adr-001-native-on-device-privacy-first)). CPU only, up to 4 threads, every platform.
- **Two language packs.** `en-es-it-pt` serves pt, es and it; `en-ru-uk` serves en, ru and uk (upstream
  does not recommend English from any other pack). With Automatic, tinylid picks among those six.
- **Files pinned twice.** Two packs, tinylid and the ONNX Silero VAD come gzipped from one pinned
  Hugging Face revision (~68 MiB download, ~78 MiB on disk). The SHA-256 of each `.gz` is checked
  on download, then the SHA-256 and size of the unpacked file.
- **Upstream gaps worked around.** 0.5 s of silence before and 0.3 s after each utterance (audio that
  opens mid-speech decodes empty, issue #107); an empty beam-search result gets one greedy pass
  (issues #160, #165). The optional paragraph model (tinypar) is not loaded.
- **Dictionary bias** goes in as context phrases.

**Why not a sidecar.** There is no upstream server to reuse, and the library is small, pure Rust and
needs no build toolchain of its own.

**Amendment (2026-12-31).** Whisper is no longer the default (Cohere Transcribe 2 Nano is, see
[ADR-012](#adr-012-cohere-transcribe-2-via-a-crispasr-sidecar-second-stt-engine)), and Whisper `small`
is no longer offered.

**Consequences.**
- ✅ The smallest model MIA offers: no engine download, ready in about a second or less. On an Apple
  M5, a 3–4 s phrase of synthetic speech took 0.1–0.3 s (release build).
- ✅ Nothing is added to the installer beyond the library's code.
- ⚠️ No isolation: unlike a sidecar, a crash inside the library takes MIA down (release builds use
  `panic = "abort"`). The model files are hash-pinned.
- ⚠️ Six languages (pt, en, es, it, ru, uk), and lower accuracy than the other models.
- ⚠️ A young upstream to review again on every update (source commit and model revision).

---

## Cross-cutting concerns

### Warm-model lifecycle
The STT model is the app's most expensive resource and the reason dictation feels instant
([ADR-004](#adr-004-warmresident-stt-for-live-dictation)). It moves through
**load → resident → swap → unload**:
- **Load** happens once — eagerly after the onboarding download gate, or lazily on first
  dictation — with progress streamed to the UI over a Tauri `Channel`.
- **Resident** state lives in a Tauri managed `State` (behind a `Mutex`/`OnceCell`); every
  subsequent utterance is inference-only.
- **Swap** (model change, or CPU↔CUDA engine change) tears down and reloads behind a brief UI
  "loading model" state.
- **Unload** is an optional idle/low-memory eviction that frees RAM and reloads lazily on the
  next press.
The `whisper-rs` in-process backend and the `whisper-server` sidecar fallback sit behind one
internal trait, runtime-selected.

### Threading (audio thread vs command execution)
Three concurrency domains must not block each other:
- **Audio capture** runs on **cpal's real-time audio callback thread** — it must never block
  (no model load, no allocation storms); it hands 16 kHz mono PCM frames to a channel.
- **STT inference** runs on a **dedicated worker** (not the audio thread, not the UI/command
  thread) so a long transcription never stalls capture or the HUD.
- **Tauri commands** execute off the UI thread; long work (model load, transcription) reports
  progress via `Channel` and is **cancellable** via a managed `State` cancel flag (reusing
  Toolzy's cancel pattern). The global hotkey and tray callbacks dispatch onto this machinery
  rather than doing work inline.

### The injection trait + clipboard save/restore
Text injection ([ADR-005](#adr-005-system-wide-text-injection-on-windows)) is a Rust **trait**
with a runtime-selected backend: `enigo`/`SendInput` Unicode by default, `arboard` clipboard +
simulated `Ctrl+V` for long text. The clipboard path **must save the user's current clipboard
before pasting and restore it immediately after** — leaving the user's clipboard exactly as it
was is a hard requirement, not a nicety. Decision/arg helpers are pure and carry `#[cfg(test)]`
cargo tests. The trait also localizes the UIPI/elevation limitation and leaves room for future
per-app rules and per-OS backends.

### Privacy
No telemetry, no uploads, no MIA server in any path; **voice audio and transcripts never leave
the device**. The default dictation path is fully offline. Exactly **two** outbound request
types exist, both direct from the user's machine and unrelated to voice content: (1) the
**updater's startup version check** against GitHub Releases ([ADR-009](#adr-009-distribution--signed-in-app-auto-update)),
and (2) the **on-demand model download** from Hugging Face — Whisper/Silero weights and the
optional CUDA engine — Rust-side via `ureq`, user-initiated behind the onboarding download gate
([ADR-007](#adr-007-on-demand-model-download--cpu-bundled--optional-cuda-engine)). The webview
runs under a restrictive CSP (`tauri.conf.json` → `app.security.csp`), with no remote scripts.

### Future: file-transcription mode (reusing Toolzy's ffmpeg path)
A backlog **file-transcription mode** ([ROADMAP.md](../ROADMAP.md) Phase 5) would let users drop
an audio/video file and get a transcript — the original Toolzy use case. It would **reuse
Toolzy's ffmpeg preprocessing path** (decode/resample any input to 16 kHz mono WAV) feeding the
same warm Whisper model, rather than the live cpal capture path. The STT engine, model registry,
and anti-hallucination flags are shared; only the *front end* of the pipeline (file + ffmpeg vs
live mic + VAD) differs. This is explicitly out of scope for v1.

---

## Cross-references

- [README.md](../../README.md) · [CLAUDE.md](../../CLAUDE.md)
- [ROADMAP.md](../ROADMAP.md)
- Specs: [dictation.md](dictation.md) · [speech-to-text.md](speech-to-text.md) ·
  [audio-capture.md](audio-capture.md) · [text-injection.md](text-injection.md) ·
  [text-cleanup.md](text-cleanup.md) · [hotkeys.md](hotkeys.md) · [tray-and-hud.md](tray-and-hud.md) ·
  [onboarding.md](onboarding.md) · [settings.md](settings.md) ·
  [custom-dictionary.md](custom-dictionary.md) · [snippets.md](snippets.md) ·
  [dictation-history.md](dictation-history.md) · [ai-commands.md](ai-commands.md) ·
  [design-system.md](design-system.md) · [_template.md](_template.md)
