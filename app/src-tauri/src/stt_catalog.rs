//! STT model registry — every speech model MIA offers, across the warm engines:
//! Whisper on `whisper-server` (whisper.cpp, ADR-003), Cohere Transcribe 2 on the
//! CrispASR sidecar (ADR-012) and TinyASR inside MIA itself (ADR-013). Pure data + pure
//! lookups (cargo-tested); the download and warm-up code in `stt.rs` reads everything
//! about a model from here.

use serde::Serialize;

/// Which warm engine runs a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelFamily {
    /// OpenAI Whisper on `whisper-server` (whisper.cpp) — the default engine.
    Whisper,
    /// Cohere Transcribe 2 on the CrispASR sidecar (`--backend cohere_v2`).
    Cohere,
    /// TinyASR, in process on the CPU (`tinyasr_engine.rs`) — no sidecar.
    TinyAsr,
}

impl ModelFamily {
    /// `WarmStatus.backend` value reported to the UI for this family.
    pub fn backend_name(self) -> &'static str {
        match self {
            ModelFamily::Whisper => "whisperServer",
            ModelFamily::Cohere => "crispasr",
            ModelFamily::TinyAsr => "tinyAsr",
        }
    }

    /// Prefix of the error when a transcription request fails.
    pub fn engine_label(self) -> &'static str {
        match self {
            ModelFamily::Whisper => "whisper engine",
            ModelFamily::Cohere => "Cohere engine",
            ModelFamily::TinyAsr => "TinyASR engine",
        }
    }

    /// The model family's name in user-facing messages.
    fn product_name(self) -> &'static str {
        match self {
            ModelFamily::Whisper => "Whisper",
            ModelFamily::Cohere => "Cohere Transcribe 2",
            ModelFamily::TinyAsr => "TinyASR",
        }
    }
}

/// The hash and size of the `.gz` a file is served as, checked before unpacking.
pub struct GzipArchive {
    pub sha256: &'static str,
    pub size_bytes: u64,
}

/// One file of a model: what is installed, where it comes from and how to verify it.
pub struct ModelFile {
    /// File name inside `app_data/models/`.
    pub file: &'static str,
    /// Hugging Face resolve URL — the only network use (ADR-001/007).
    pub url: &'static str,
    /// Pinned SHA-256 and size of the installed file.
    pub sha256: &'static str,
    pub size_bytes: u64,
    /// Set when the URL serves the file gzipped.
    pub gzip: Option<GzipArchive>,
}

impl ModelDef {
    /// The whole download, which one progress bar covers.
    pub fn download_bytes(&self) -> u64 {
        self.files.iter().map(ModelFile::download_bytes).sum()
    }
}

impl ModelFile {
    /// Bytes that cross the network for this file.
    pub fn download_bytes(&self) -> u64 {
        self.gzip.as_ref().map_or(self.size_bytes, |gz| gz.size_bytes)
    }
}

/// One downloadable model: what it is and the files it is made of.
pub struct ModelDef {
    pub id: &'static str,
    pub label: &'static str,
    pub family: ModelFamily,
    /// All of them are needed: the model counts as installed only with every one.
    pub files: &'static [ModelFile],
    /// The whole download, in MiB.
    pub size_mb: u32,
    /// The latency-friendly default for live dictation; the UI flags it so the
    /// onboarding picker and the Hub stay consistent (onboarding.md Rule 7).
    pub recommended: bool,
}

/// TinyASR's files, as `tinyasr_engine` opens them.
pub const TINYASR_LATIN_FILE: &str = "en-es-it-pt.tzf";
pub const TINYASR_CYRILLIC_FILE: &str = "en-ru-uk.tzf";
/// Prefixed: it is a different file from the Whisper engines' ggml Silero VAD.
pub const TINYASR_VAD_FILE: &str = "tinyasr-silero_vad.onnx";
pub const TINYASR_LID_FILE: &str = "tinylid.bin";

/// Pinned to one Hugging Face revision: a newer model needs new hashes and a new review.
const TINYASR_FILES: &[ModelFile] = &[
    ModelFile {
        file: TINYASR_LATIN_FILE,
        url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/en-es-it-pt.tzf.gz",
        sha256: "93d31b5893148bc52012611ad0075fd84d1b51eee5b32bac8fca39fa1c8afdf3",
        size_bytes: 36_923_569,
        gzip: Some(GzipArchive {
            sha256: "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20",
            size_bytes: 32_201_841,
        }),
    },
    ModelFile {
        file: TINYASR_CYRILLIC_FILE,
        url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/en-ru-uk.tzf.gz",
        sha256: "78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69",
        size_bytes: 38_257_705,
        gzip: Some(GzipArchive {
            sha256: "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53",
            size_bytes: 33_400_935,
        }),
    },
    ModelFile {
        file: TINYASR_VAD_FILE,
        url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/silero_vad.onnx.gz",
        sha256: "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31",
        size_bytes: 2_204_103,
        gzip: Some(GzipArchive {
            sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
            size_bytes: 1_936_861,
        }),
    },
    ModelFile {
        file: TINYASR_LID_FILE,
        url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/tinylid.bin.gz",
        sha256: "fd4535843d26625a3267b5ca269e145007c62188da718672930bb409653e64bc",
        size_bytes: 4_443_098,
        gzip: Some(GzipArchive {
            sha256: "40237963d6012b31ac8a62a3efe887f0a1a1a07ed6dd99bf0b3e48b739029876",
            size_bytes: 3_877_996,
        }),
    },
];

/// For *dictation* the default favours latency, so the list leads with `small`
/// (speech-to-text.md §4). Cohere (ADR-012) and TinyASR (ADR-013) are opt-in.
pub const MODELS: &[ModelDef] = &[
    ModelDef {
        id: "small",
        label: "Small",
        family: ModelFamily::Whisper,
        files: &[ModelFile {
            file: "ggml-small.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin",
            sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
            size_bytes: 487_601_967,
            gzip: None,
        }],
        size_mb: 466,
        recommended: true,
    },
    ModelDef {
        id: "medium",
        label: "Medium",
        family: ModelFamily::Whisper,
        files: &[ModelFile {
            file: "ggml-medium.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-medium.bin",
            sha256: "6c14d5adee5f86394037b4e4e8b59f1673b6cee10e3cf0b11bbdbee79c156208",
            size_bytes: 1_533_763_059,
            gzip: None,
        }],
        size_mb: 1500,
        recommended: false,
    },
    ModelDef {
        id: "large-v3-turbo",
        label: "Large v3 Turbo",
        family: ModelFamily::Whisper,
        files: &[ModelFile {
            file: "ggml-large-v3-turbo.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin",
            sha256: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
            size_bytes: 1_624_555_275,
            gzip: None,
        }],
        size_mb: 1600,
        recommended: false,
    },
    ModelDef {
        id: "large-v3",
        label: "Large v3",
        family: ModelFamily::Whisper,
        files: &[ModelFile {
            file: "ggml-large-v3.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3.bin",
            sha256: "64d182b440b98d5203c4f9bd541544d84c605196c4f7b845dfa11fb23594d1e2",
            size_bytes: 3_095_033_483,
            gzip: None,
        }],
        size_mb: 3100,
        recommended: false,
    },
    ModelDef {
        id: "cohere-transcribe-2-nano",
        label: "Cohere Transcribe 2 Nano",
        family: ModelFamily::Cohere,
        files: &[ModelFile {
            file: "cohere-transcribe-2-nano-q8_0.gguf",
            url: "https://huggingface.co/cstr/cohere-transcribe-2.0-nano-GGUF/resolve/main/cohere-transcribe-2-nano-q8_0.gguf",
            sha256: "190d17c4cc5eb57cea55d4b8dae41ec1c033c6f7e8a7bd1efcd526d0cc4e9037",
            size_bytes: 504_498_240,
            gzip: None,
        }],
        size_mb: 481,
        recommended: false,
    },
    ModelDef {
        id: "cohere-transcribe-2",
        label: "Cohere Transcribe 2",
        family: ModelFamily::Cohere,
        files: &[ModelFile {
            file: "cohere-transcribe-2-q8_0.gguf",
            url: "https://huggingface.co/cstr/cohere-transcribe-2.0-GGUF/resolve/main/cohere-transcribe-2-q8_0.gguf",
            sha256: "4f9e7fa9b5af1f4f993d6984f2218ffa38502a8578dc821f99aecefbea561820",
            size_bytes: 2_313_732_064,
            gzip: None,
        }],
        size_mb: 2207,
        recommended: false,
    },
    ModelDef {
        id: "tinyasr",
        label: "TinyASR",
        family: ModelFamily::TinyAsr,
        files: TINYASR_FILES,
        size_mb: 68,
        recommended: false,
    },
];

/// The languages of the two TinyASR packs MIA installs (`tinyasr_engine::Pack`).
pub const TINYASR_LANGUAGES: &[&str] = &["en", "es", "it", "pt", "ru", "uk"];

/// The 14 languages Cohere Transcribe 2 was trained on (model card). Any other
/// code makes CrispASR return an empty transcript with HTTP 200 — no error — so
/// MIA refuses it before the request instead of silently typing nothing.
pub const COHERE_LANGUAGES: &[&str] = &[
    "ar", "de", "el", "en", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt", "vi", "zh",
];

/// The registry entry for `id`, or `None` for an unknown id.
pub fn model_def(id: &str) -> Option<&'static ModelDef> {
    MODELS.iter().find(|m| m.id == id)
}

/// Models offered on this system. Cohere needs a pinned CrispASR build: Windows x64
/// or macOS on Apple Silicon (ADR-012).
pub fn offered_models() -> impl Iterator<Item = &'static ModelDef> {
    MODELS.iter().filter(|m| is_offered(m))
}

/// Whether this OS offers the model — the picker and the engine use the same rule.
pub fn is_offered(model: &ModelDef) -> bool {
    offered_on(model.family, crate::crispasr::SUPPORTED)
}

fn offered_on(family: ModelFamily, crisp_supported: bool) -> bool {
    family != ModelFamily::Cohere || crisp_supported
}

/// Dictation languages a family understands; `None` = any Whisper language (~99).
pub fn supported_languages(family: ModelFamily) -> Option<&'static [&'static str]> {
    match family {
        ModelFamily::Whisper => None,
        ModelFamily::Cohere => Some(COHERE_LANGUAGES),
        ModelFamily::TinyAsr => Some(TINYASR_LANGUAGES),
    }
}

/// The dictionary bias (custom-dictionary.md Rule 13) reaches Whisper as its initial
/// prompt and TinyASR as context phrases; cohere_v2 takes neither.
pub fn supports_bias_prompt(family: ModelFamily) -> bool {
    family != ModelFamily::Cohere
}

/// The sidecar engines gate silence with the ggml Silero VAD that MIA downloads beside
/// them; TinyASR brings its own ONNX one among its files.
pub fn needs_ggml_vad(family: ModelFamily) -> bool {
    family != ModelFamily::TinyAsr
}

/// Whether the dictionary bias prompt reaches recognition for model `id`. Unknown
/// ids answer `true`, so the long-standing Whisper behaviour stays the default.
pub fn model_supports_bias(id: &str) -> bool {
    match model_def(id) {
        Some(model) => supports_bias_prompt(model.family),
        None => true,
    }
}

/// Validate the dictation language for a family: Whisper takes any code; the others
/// take `None` (detection) or one of their `supported_languages`.
pub fn checked_language(family: ModelFamily, language: Option<&str>) -> Result<Option<&str>, String> {
    let (Some(list), Some(code)) = (supported_languages(family), language) else {
        return Ok(language);
    };
    if list.contains(&code) {
        Ok(Some(code))
    } else {
        Err(format!(
            "language not supported by {}: {code}. Pick another dictation language or a Whisper model.",
            family.product_name()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_ids_resolve_and_unknown_do_not() {
        let large = model_def("large-v3").unwrap();
        assert_eq!(
            large.files[0].url,
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3.bin"
        );
        assert_eq!(model_def("small").unwrap().files[0].file, "ggml-small.bin");
        assert_eq!(
            model_def("small").unwrap().files[0].sha256,
            "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b"
        );
        assert!(model_def("nope").is_none());
    }

    fn is_sha256(hash: &str) -> bool {
        hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit())
    }

    fn assert_pinned(file: &ModelFile) {
        assert!(is_sha256(file.sha256), "{}", file.file);
        assert!(file.size_bytes > 0, "{}", file.file);
        assert_eq!(file.url.ends_with(".gz"), file.gzip.is_some(), "{}", file.file);
        if let Some(gz) = &file.gzip {
            assert!(is_sha256(gz.sha256) && gz.size_bytes < file.size_bytes, "{}", file.file);
        }
    }

    #[test]
    fn every_entry_is_consistent_with_its_family() {
        for (i, m) in MODELS.iter().enumerate() {
            assert!(MODELS[i + 1..].iter().all(|o| o.id != m.id), "duplicate id {}", m.id);
            m.files.iter().for_each(assert_pinned);
            let first = &m.files[0];
            match m.family {
                ModelFamily::Whisper => {
                    assert_eq!(first.file, format!("ggml-{}.bin", m.id));
                    assert!(first.url.ends_with(first.file), "{}", m.id);
                    assert!(first.url.starts_with("https://huggingface.co/ggerganov/whisper.cpp/"));
                }
                ModelFamily::Cohere => {
                    assert!(first.file.ends_with(".gguf"), "{}", m.id);
                    assert!(first.url.ends_with(first.file), "{}", m.id);
                    assert!(first.url.starts_with("https://huggingface.co/cstr/"), "{}", m.id);
                }
                ModelFamily::TinyAsr => {
                    assert!(m.files.iter().all(|f| f.url.starts_with(
                        "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c"
                    )));
                }
            }
        }
    }

    #[test]
    fn tinyasr_is_four_gzipped_files_of_68_mib() {
        let tiny = model_def("tinyasr").unwrap();
        assert_eq!(tiny.family, ModelFamily::TinyAsr);
        let names: Vec<_> = tiny.files.iter().map(|f| f.file).collect();
        assert_eq!(
            names,
            ["en-es-it-pt.tzf", "en-ru-uk.tzf", "tinyasr-silero_vad.onnx", "tinylid.bin"]
        );
        assert_eq!(tiny.download_bytes(), 71_417_633);
        assert_eq!(u64::from(tiny.size_mb), tiny.download_bytes() >> 20);
        assert!(!tiny.recommended);
    }

    #[test]
    fn tinyasr_is_offered_everywhere_and_needs_no_ggml_vad() {
        assert!(offered_on(ModelFamily::TinyAsr, false));
        assert!(!needs_ggml_vad(ModelFamily::TinyAsr));
        assert!(needs_ggml_vad(ModelFamily::Whisper) && needs_ggml_vad(ModelFamily::Cohere));
    }

    #[test]
    fn tinyasr_refuses_other_languages_by_its_own_name() {
        assert_eq!(checked_language(ModelFamily::TinyAsr, Some("uk")), Ok(Some("uk")));
        assert_eq!(checked_language(ModelFamily::TinyAsr, None), Ok(None));
        let err = checked_language(ModelFamily::TinyAsr, Some("fr")).unwrap_err();
        assert!(err.contains("TinyASR") && err.contains("fr") && !err.contains("Cohere"), "{err}");
    }

    #[test]
    fn cohere_models_are_registered_with_pinned_files() {
        let nano = model_def("cohere-transcribe-2-nano").unwrap();
        assert_eq!(nano.family, ModelFamily::Cohere);
        assert_eq!(nano.files[0].size_bytes, 504_498_240);
        let big = model_def("cohere-transcribe-2").unwrap();
        assert_eq!(big.family, ModelFamily::Cohere);
        assert_eq!(big.files[0].size_bytes, 2_313_732_064);
        assert_eq!(
            big.files[0].sha256,
            "4f9e7fa9b5af1f4f993d6984f2218ffa38502a8578dc821f99aecefbea561820"
        );
    }

    #[test]
    fn small_is_the_only_recommended_model() {
        let recommended: Vec<_> = MODELS.iter().filter(|m| m.recommended).map(|m| m.id).collect();
        assert_eq!(recommended, vec!["small"]);
    }

    #[test]
    fn cohere_accepts_only_its_languages() {
        assert_eq!(checked_language(ModelFamily::Cohere, Some("pt")), Ok(Some("pt")));
        assert_eq!(checked_language(ModelFamily::Cohere, None), Ok(None));
        let err = checked_language(ModelFamily::Cohere, Some("ru")).unwrap_err();
        assert!(err.contains("ru"), "{err}");
        // Whisper keeps taking any code.
        assert_eq!(checked_language(ModelFamily::Whisper, Some("ru")), Ok(Some("ru")));
        assert_eq!(COHERE_LANGUAGES.len(), 14);
    }

    #[test]
    fn bias_reaches_every_engine_but_cohere() {
        assert!(model_supports_bias("small"));
        assert!(model_supports_bias("tinyasr"));
        assert!(!model_supports_bias("cohere-transcribe-2-nano"));
        assert!(!model_supports_bias("cohere-transcribe-2"));
        assert!(model_supports_bias("unknown-id"));
    }

    #[test]
    fn cohere_is_offered_only_with_a_crispasr_build() {
        assert!(offered_on(ModelFamily::Whisper, false));
        assert!(offered_on(ModelFamily::Whisper, true));
        assert!(offered_on(ModelFamily::Cohere, true));
        assert!(!offered_on(ModelFamily::Cohere, false));
    }

    #[test]
    fn is_offered_matches_the_platform_rule() {
        assert!(is_offered(model_def("small").unwrap()));
        assert_eq!(
            is_offered(model_def("cohere-transcribe-2").unwrap()),
            cfg!(any(windows, all(target_os = "macos", target_arch = "aarch64")))
        );
    }

    #[test]
    fn family_names_for_status_and_errors() {
        assert_eq!(ModelFamily::Whisper.backend_name(), "whisperServer");
        assert_eq!(ModelFamily::Cohere.backend_name(), "crispasr");
        assert_eq!(ModelFamily::Cohere.engine_label(), "Cohere engine");
        assert_eq!(ModelFamily::TinyAsr.backend_name(), "tinyAsr");
        assert_eq!(ModelFamily::TinyAsr.engine_label(), "TinyASR engine");
        assert_eq!(serde_json::to_string(&ModelFamily::TinyAsr).unwrap(), "\"tinyAsr\"");
    }
}
