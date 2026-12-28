//! CrispASR — the warm sidecar that runs Cohere Transcribe 2 models (ADR-012).
//! Same shape as `whisper-server` (ADR-004): spawned once with the model loaded,
//! then fed in-memory WAV over localhost `/inference` (ADR-001). Its binaries are
//! downloaded on demand from a pinned CrispASR release and SHA-256 verified
//! (ADR-007) — never bundled. The pure helpers here are cargo-tested; spawning and
//! downloading reuse the generic engine machinery in `stt.rs`.

use std::path::Path;
use std::time::Duration;

/// CrispASR executable name inside the release archives.
#[cfg(windows)]
pub const CRISP_BIN: &str = "crispasr.exe";
#[cfg(not(windows))]
pub const CRISP_BIN: &str = "crispasr";

/// One pinned CrispASR release archive (v0.8.57, MIT).
pub struct EngineAsset {
    pub url: &'static str,
    pub sha256: &'static str,
}

/// Default CPU build (~10 MB): `crispasr.exe` + `openblas.dll`. Needs AVX2 + FMA.
pub static CPU_ASSET: EngineAsset = EngineAsset {
    url: "https://github.com/CrispStrobe/CrispASR/releases/download/v0.8.57/crispasr-windows-x86_64-cpu.zip",
    sha256: "08beddf6eb2fed9e4c099211945e0ddb591c16b8825edee46b664a2b2d04807e",
};

/// CPU build for processors without AVX2/FMA.
pub static CPU_LEGACY_ASSET: EngineAsset = EngineAsset {
    url: "https://github.com/CrispStrobe/CrispASR/releases/download/v0.8.57/crispasr-windows-x86_64-cpu-legacy.zip",
    sha256: "58bc5caa5c41ebb96d5ef6ec34777b071882e203669b501acc0d445ea3f12e01",
};

/// Self-contained NVIDIA build (~800 MB zip): CUDA 12.8 runtime + cuBLAS DLLs
/// inside, so it needs only an NVIDIA driver — like the whisper CUDA engine.
pub static CUDA_ASSET: EngineAsset = EngineAsset {
    url: "https://github.com/CrispStrobe/CrispASR/releases/download/v0.8.57/crispasr-windows-x86_64-cuda.zip",
    sha256: "4b05f79318c5938f476ff850b4493b21ea30dd1200d9fc4ff2c0a857d004df6a",
};

/// Apple Silicon build (~19 MB): `crispasr` + `libc2pa_c.dylib` (found through
/// `@loader_path`), Metal shaders embedded. It is the GPU build, so macOS needs no
/// second engine download.
pub static METAL_ASSET: EngineAsset = EngineAsset {
    url: "https://github.com/CrispStrobe/CrispASR/releases/download/v0.8.57/crispasr-macos-arm64.tar.gz",
    sha256: "b66466005a270ed7b1a2cb43c98e8815d6de74fbe0e9f4b735dc7a102494e02a",
};

/// Whether a pinned, tested CrispASR build exists for this system.
pub const SUPPORTED: bool = cfg!(any(windows, all(target_os = "macos", target_arch = "aarch64")));

/// The build fetched with the first Cohere model: Metal on macOS, else the CPU build
/// for this processor.
pub fn base_asset(macos: bool, avx2_fma: bool) -> &'static EngineAsset {
    if macos {
        &METAL_ASSET
    } else if avx2_fma {
        &CPU_ASSET
    } else {
        &CPU_LEGACY_ASSET
    }
}

/// True when the CPU has AVX2 and FMA (what the default CPU build is compiled for).
pub fn host_has_avx2_fma() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

/// Startup args for the warm CrispASR server. Mirrors whisper-server's policy:
/// localhost only, the model loaded once, the same Silero VAD file gating silence
/// with the same anti-mid-word-cut tuning (speech-to-text.md Rule 7), and
/// `verbatim` output so MIA's own deterministic cleanup decides what to drop.
pub fn server_args(model: &Path, vad_model: &Path, port: u16, threads: usize) -> Vec<String> {
    vec![
        "--server".into(),
        "--host".into(),
        "127.0.0.1".into(),
        "--port".into(),
        port.to_string(),
        "--backend".into(),
        "cohere_v2".into(),
        "-m".into(),
        model.to_string_lossy().into_owned(),
        "-t".into(),
        threads.to_string(),
        "--transcript-mode".into(),
        "verbatim".into(),
        "--vad".into(),
        "--vad-model".into(),
        vad_model.to_string_lossy().into_owned(),
        "--vad-min-silence-duration-ms".into(),
        "2000".into(),
        "--vad-speech-pad-ms".into(),
        "400".into(),
    ]
}

/// Per-request `/inference` fields. Greedy decoding is cohere_v2's only mode;
/// `temperature=0.0` keeps the request explicit should CrispASR add sampling.
/// Never a `prompt`: cohere_v2 ignores it, so the dictionary acts only after the
/// transcript (custom-dictionary.md Rule 13). `language` `None` = the model's own
/// detection (weaker under ~4 s of speech).
pub fn inference_fields(language: Option<&str>) -> Vec<(String, String)> {
    let mut fields = vec![
        ("temperature".into(), "0.0".into()),
        ("response_format".into(), "json".into()),
    ];
    if let Some(lang) = language {
        fields.push(("language".into(), lang.to_string()));
    }
    fields
}

/// Extract the transcript from a CrispASR `/inference` JSON reply. CrispASR joins
/// VAD segments with spaces itself, and its segments never split a word, so any
/// stray line break becomes a space (unlike whisper-server, where it is deleted).
pub fn parse_text(body: &str) -> String {
    let text = match serde_json::from_str::<serde_json::Value>(body) {
        Ok(v) => v.get("text").and_then(|t| t.as_str()).unwrap_or("").to_string(),
        Err(_) => body.to_string(),
    };
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// CrispASR's readiness URL: 503 while the model loads, 200 once it can serve.
pub fn health_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/health")
}

/// True once `/health` answers 200. A loading server answers 503 at once, so a
/// short timeout only means "not ready yet".
pub fn health_ok(port: u16) -> bool {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(2)))
        .build()
        .into();
    agent
        .get(health_url(port))
        .call()
        .is_ok_and(|resp| resp.status() == 200)
}

/// Warm-up limit. The 2B model loads in ~3 s from a fast SSD, but a cold HDD, the
/// first CUDA initialisation or the first Metal shader compilation (~13 s on an M5,
/// cached afterwards) can take far longer.
pub fn warm_timeout(model: &str) -> Duration {
    match model {
        "cohere-transcribe-2" => Duration::from_secs(300),
        _ => Duration::from_secs(120),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_asset_fits_the_system() {
        assert!(base_asset(false, true).url.ends_with("-cpu.zip"));
        assert!(base_asset(false, false).url.ends_with("-cpu-legacy.zip"));
        // Apple Silicon has no AVX2: the flag must not send it to a Windows build.
        assert!(base_asset(true, false).url.ends_with("-macos-arm64.tar.gz"));
    }

    #[test]
    fn assets_are_pinned_to_one_release() {
        for asset in [&CPU_ASSET, &CPU_LEGACY_ASSET, &CUDA_ASSET, &METAL_ASSET] {
            assert!(asset
                .url
                .starts_with("https://github.com/CrispStrobe/CrispASR/releases/download/v0.8.57/"));
            assert_eq!(asset.sha256.len(), 64);
            assert!(asset.sha256.chars().all(|c| c.is_ascii_hexdigit()));
        }
        assert!(CUDA_ASSET.url.ends_with("-cuda.zip"));
    }

    #[test]
    fn server_args_load_cohere_on_localhost() {
        let a = server_args(Path::new("m.gguf"), Path::new("vad.bin"), 8765, 8);
        assert_eq!(a[0], "--server");
        assert!(a.windows(2).any(|w| w[0] == "--host" && w[1] == "127.0.0.1"));
        assert!(a.windows(2).any(|w| w[0] == "--port" && w[1] == "8765"));
        assert!(a.windows(2).any(|w| w[0] == "--backend" && w[1] == "cohere_v2"));
        assert!(a.windows(2).any(|w| w[0] == "-m" && w[1] == "m.gguf"));
        assert!(a.windows(2).any(|w| w[0] == "-t" && w[1] == "8"));
        assert!(a.windows(2).any(|w| w[0] == "--transcript-mode" && w[1] == "verbatim"));
    }

    #[test]
    fn server_args_reuse_the_silero_vad_tuning() {
        let a = server_args(Path::new("m.gguf"), Path::new("vad.bin"), 8765, 8);
        assert!(a.iter().any(|x| x == "--vad"));
        assert!(a.windows(2).any(|w| w[0] == "--vad-model" && w[1] == "vad.bin"));
        assert!(a
            .windows(2)
            .any(|w| w[0] == "--vad-min-silence-duration-ms" && w[1] == "2000"));
        assert!(a.windows(2).any(|w| w[0] == "--vad-speech-pad-ms" && w[1] == "400"));
    }

    #[test]
    fn inference_fields_never_send_a_prompt() {
        let f = inference_fields(Some("pt"));
        assert!(f.iter().any(|(k, v)| k == "language" && v == "pt"));
        assert!(f.iter().any(|(k, v)| k == "response_format" && v == "json"));
        assert!(f.iter().any(|(k, v)| k == "temperature" && v == "0.0"));
        assert!(!f.iter().any(|(k, _)| k == "prompt"));
        assert!(!inference_fields(None).iter().any(|(k, _)| k == "language"));
    }

    #[test]
    fn parse_text_reads_json_and_spaces_line_breaks() {
        assert_eq!(
            parse_text("{\"text\":\"Primeira parte\\nE esta é a segunda.\"}"),
            "Primeira parte E esta é a segunda."
        );
        assert_eq!(parse_text(r#"{"text":"  olá   mundo  "}"#), "olá mundo");
        assert_eq!(parse_text(r#"{"text":"","segments":[]}"#), "");
        assert_eq!(parse_text(r#"{"other":1}"#), "");
        assert_eq!(parse_text("plain body"), "plain body");
    }

    #[test]
    fn health_url_and_timeouts() {
        assert_eq!(health_url(8765), "http://127.0.0.1:8765/health");
        assert_eq!(warm_timeout("cohere-transcribe-2"), Duration::from_secs(300));
        assert_eq!(warm_timeout("cohere-transcribe-2-nano"), Duration::from_secs(120));
    }
}
