//! STT model registry — every speech model MIA offers, across both warm engines:
//! Whisper on `whisper-server` (whisper.cpp, ADR-003) and Cohere Transcribe 2 on the
//! CrispASR sidecar (ADR-012). Pure data + pure lookups (cargo-tested); the download
//! and warm-up code in `stt.rs` reads everything about a model from here.

use serde::Serialize;

/// Which warm engine runs a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelFamily {
    /// OpenAI Whisper on `whisper-server` (whisper.cpp) — the default engine.
    Whisper,
    /// Cohere Transcribe 2 on the CrispASR sidecar (`--backend cohere_v2`).
    Cohere,
}

impl ModelFamily {
    /// `WarmStatus.backend` value reported to the UI for this family.
    pub fn backend_name(self) -> &'static str {
        match self {
            ModelFamily::Whisper => "whisperServer",
            ModelFamily::Cohere => "crispasr",
        }
    }

    /// Prefix of the error when a transcription request fails.
    pub fn engine_label(self) -> &'static str {
        match self {
            ModelFamily::Whisper => "whisper engine",
            ModelFamily::Cohere => "Cohere engine",
        }
    }
}

/// One downloadable model: what it is, where it comes from and how to verify it.
pub struct ModelDef {
    pub id: &'static str,
    pub label: &'static str,
    pub family: ModelFamily,
    /// File name inside `app_data/models/`.
    pub file: &'static str,
    /// Hugging Face resolve URL — the only network use (ADR-001/007).
    pub url: &'static str,
    /// Pinned SHA-256, checked on the `.part` before the file is published.
    pub sha256: &'static str,
    pub size_mb: u32,
    pub size_bytes: u64,
    /// The latency-friendly default for live dictation; the UI flags it so the
    /// onboarding picker and the Hub stay consistent (onboarding.md Rule 7).
    pub recommended: bool,
}

/// For *dictation* the default favours latency, so the list leads with `small`
/// (speech-to-text.md §4). Cohere models are opt-in (ADR-012).
pub const MODELS: &[ModelDef] = &[
    ModelDef {
        id: "small",
        label: "Small",
        family: ModelFamily::Whisper,
        file: "ggml-small.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin",
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
        size_mb: 466,
        size_bytes: 487_601_967,
        recommended: true,
    },
    ModelDef {
        id: "medium",
        label: "Medium",
        family: ModelFamily::Whisper,
        file: "ggml-medium.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-medium.bin",
        sha256: "6c14d5adee5f86394037b4e4e8b59f1673b6cee10e3cf0b11bbdbee79c156208",
        size_mb: 1500,
        size_bytes: 1_533_763_059,
        recommended: false,
    },
    ModelDef {
        id: "large-v3-turbo",
        label: "Large v3 Turbo",
        family: ModelFamily::Whisper,
        file: "ggml-large-v3-turbo.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin",
        sha256: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
        size_mb: 1600,
        size_bytes: 1_624_555_275,
        recommended: false,
    },
    ModelDef {
        id: "large-v3",
        label: "Large v3",
        family: ModelFamily::Whisper,
        file: "ggml-large-v3.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3.bin",
        sha256: "64d182b440b98d5203c4f9bd541544d84c605196c4f7b845dfa11fb23594d1e2",
        size_mb: 3100,
        size_bytes: 3_095_033_483,
        recommended: false,
    },
    ModelDef {
        id: "cohere-transcribe-2-nano",
        label: "Cohere Transcribe 2 Nano",
        family: ModelFamily::Cohere,
        file: "cohere-transcribe-2-nano-q8_0.gguf",
        url: "https://huggingface.co/cstr/cohere-transcribe-2.0-nano-GGUF/resolve/main/cohere-transcribe-2-nano-q8_0.gguf",
        sha256: "190d17c4cc5eb57cea55d4b8dae41ec1c033c6f7e8a7bd1efcd526d0cc4e9037",
        size_mb: 481,
        size_bytes: 504_498_240,
        recommended: false,
    },
    ModelDef {
        id: "cohere-transcribe-2",
        label: "Cohere Transcribe 2",
        family: ModelFamily::Cohere,
        file: "cohere-transcribe-2-q8_0.gguf",
        url: "https://huggingface.co/cstr/cohere-transcribe-2.0-GGUF/resolve/main/cohere-transcribe-2-q8_0.gguf",
        sha256: "4f9e7fa9b5af1f4f993d6984f2218ffa38502a8578dc821f99aecefbea561820",
        size_mb: 2207,
        size_bytes: 2_313_732_064,
        recommended: false,
    },
];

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
    family == ModelFamily::Whisper || crisp_supported
}

/// Dictation languages a family understands; `None` = any Whisper language (~99).
pub fn supported_languages(family: ModelFamily) -> Option<&'static [&'static str]> {
    match family {
        ModelFamily::Whisper => None,
        ModelFamily::Cohere => Some(COHERE_LANGUAGES),
    }
}

/// Only Whisper reads an initial prompt; cohere_v2 ignores it, so the dictionary
/// bias (custom-dictionary.md Rule 13) is Whisper-only.
pub fn supports_bias_prompt(family: ModelFamily) -> bool {
    family == ModelFamily::Whisper
}

/// Whether the dictionary bias prompt reaches recognition for model `id`. Unknown
/// ids answer `true`, so the long-standing Whisper behaviour stays the default.
pub fn model_supports_bias(id: &str) -> bool {
    match model_def(id) {
        Some(model) => supports_bias_prompt(model.family),
        None => true,
    }
}

/// Validate the dictation language for a family: Whisper takes any code; Cohere
/// takes `None` (its own detection) or one of `COHERE_LANGUAGES`.
pub fn checked_language(family: ModelFamily, language: Option<&str>) -> Result<Option<&str>, String> {
    let (Some(list), Some(code)) = (supported_languages(family), language) else {
        return Ok(language);
    };
    if list.contains(&code) {
        Ok(Some(code))
    } else {
        Err(format!(
            "language not supported by Cohere Transcribe 2: {code}. Pick another dictation language or a Whisper model."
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
            large.url,
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3.bin"
        );
        assert_eq!(model_def("small").unwrap().file, "ggml-small.bin");
        assert_eq!(
            model_def("small").unwrap().sha256,
            "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b"
        );
        assert!(model_def("nope").is_none());
    }

    #[test]
    fn every_entry_is_consistent_with_its_family() {
        for (i, m) in MODELS.iter().enumerate() {
            assert!(MODELS[i + 1..].iter().all(|o| o.id != m.id), "duplicate id {}", m.id);
            assert!(m.url.ends_with(m.file), "{}", m.id);
            assert_eq!(m.sha256.len(), 64, "{}", m.id);
            assert!(m.sha256.chars().all(|c| c.is_ascii_hexdigit()), "{}", m.id);
            match m.family {
                ModelFamily::Whisper => {
                    assert_eq!(m.file, format!("ggml-{}.bin", m.id));
                    assert!(m.url.starts_with("https://huggingface.co/ggerganov/whisper.cpp/"));
                }
                ModelFamily::Cohere => {
                    assert!(m.file.ends_with(".gguf"), "{}", m.id);
                    assert!(m.url.starts_with("https://huggingface.co/cstr/"), "{}", m.id);
                }
            }
        }
    }

    #[test]
    fn cohere_models_are_registered_with_pinned_files() {
        let nano = model_def("cohere-transcribe-2-nano").unwrap();
        assert_eq!(nano.family, ModelFamily::Cohere);
        assert_eq!(nano.size_bytes, 504_498_240);
        let big = model_def("cohere-transcribe-2").unwrap();
        assert_eq!(big.family, ModelFamily::Cohere);
        assert_eq!(big.size_bytes, 2_313_732_064);
        assert_eq!(
            big.sha256,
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
    fn bias_prompt_is_whisper_only() {
        assert!(model_supports_bias("small"));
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
    }
}
