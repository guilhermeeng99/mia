//! TinyASR (ADR-013): the in-process speech engine. Unlike Whisper and Cohere there is no
//! sidecar — the vendored `tinyasr` crate (`vendor/tinyasr`) holds the models in MIA's own
//! memory and recognizes on the CPU. An utterance never leaves memory (ADR-001).

use crate::tinyasr_packs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tinyasr::{lid, Models, Transcription, Word, DEFAULT_BEAM, DEFAULT_CONTEXT_SCORE, SAMPLE_RATE};

use crate::stt::Transcript;
use crate::stt_catalog::{
    TINYASR_CYRILLIC_FILE, TINYASR_LATIN_FILE, TINYASR_LID_FILE, TINYASR_VAD_FILE,
};

/// More threads than this stop paying off and start competing with the focused app.
const MAX_THREADS: usize = 4;
/// Silence added around an utterance: push-to-talk often starts inside a word, and audio
/// that opens in the middle of speech decodes as nothing (upstream issue #107).
const LEAD_SILENCE: usize = SAMPLE_RATE as usize / 2;
const TAIL_SILENCE: usize = SAMPLE_RATE as usize * 3 / 10;

/// What Automatic chooses among. Russian and Ukrainian are only used when picked: with
/// them in the list, one short Portuguese word ("Não") came out in Cyrillic.
const DETECTABLE: &[&str] = &["pt", "en", "es", "it"];

/// The two base packs and the optional language file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pack {
    /// `en-es-it-pt`
    Latin,
    /// `en-ru-uk`
    Cyrillic,
    Additional(&'static str),
}

/// The pack that recognizes `language` (a plain code, never "pt-BR"). English goes to the
/// Cyrillic pack: upstream does not recommend the English of the other one.
fn pack_for(language: &str) -> Option<Pack> {
    match language {
        "pt" | "es" | "it" => Some(Pack::Latin),
        "en" | "ru" | "uk" => Some(Pack::Cyrillic),
        _ => tinyasr_packs::optional(language).map(|file| Pack::Additional(file.file)),
    }
}

/// Every TinyASR model, loaded once and kept warm (ADR-004). Read-only after loading.
pub struct Engine {
    latin: Arc<Models>,
    cyrillic: Arc<Models>,
    dir: PathBuf,
    extra: Mutex<Option<(&'static str, Arc<Models>)>>,
    detector: lid::Model,
}

impl Engine {
    /// Load from the folder holding the four files of the catalog entry.
    pub fn load(dir: &Path) -> Result<Engine, String> {
        let threads = thread_count(std::thread::available_parallelism().map_or(1, |n| n.get()));
        Ok(Engine {
            latin: Arc::new(load_pack(dir, TINYASR_LATIN_FILE, threads)?),
            cyrillic: Arc::new(load_pack(dir, TINYASR_CYRILLIC_FILE, threads)?),
            dir: dir.into(),
            extra: Mutex::new(None),
            detector: load_detector(dir, threads)?,
        })
    }

    // Keep memory bounded even if the user has downloaded every language.
    fn additional(&self, file: &'static str) -> Result<Arc<Models>, String> {
        let mut cache = self.extra.lock().map_err(|_| "TinyASR pack lock failed")?;
        if let Some((_, models)) = cache.as_ref().filter(|(name, _)| *name == file) {
            return Ok(models.clone());
        }
        let threads = thread_count(std::thread::available_parallelism().map_or(1, |n| n.get()));
        let models = Arc::new(load_pack(&self.dir, file, threads)?);
        *cache = Some((file, models.clone()));
        Ok(models)
    }

    /// Transcribe 16 kHz mono PCM. `language` None detects it, and only then does the
    /// reply name one. `bias` is the dictionary's comma-joined term list.
    pub fn transcribe(
        &self,
        samples: &[f32],
        language: Option<&str>,
        bias: Option<&str>,
    ) -> Result<Transcript, String> {
        let detected = match language {
            Some(_) => None,
            None => match self.detect(samples) {
                Some(code) => Some(code),
                // No speech to identify, so there is nothing to type either.
                None => return Ok(Transcript { text: String::new(), language: None }),
            },
        };
        let code = language.or(detected.as_deref()).unwrap_or_default();
        let models = match pack_for(code) {
            Some(Pack::Latin) => self.latin.clone(),
            Some(Pack::Cyrillic) => self.cyrillic.clone(),
            Some(Pack::Additional(file)) => self.additional(file)?,
            None => return Err(format!("TinyASR engine failed: no model for language {code}")),
        };
        let audio = pad_with_silence(samples);
        let phrases = bias_phrases(bias);
        let text = with_greedy_retry(|beam| {
            recognize(&models, tinyasr_packs::decoder_code(code), &audio, &phrases, beam)
        })?;
        Ok(Transcript { text: without_trailing_ellipsis(text), language: detected })
    }

    fn detect(&self, samples: &[f32]) -> Option<String> {
        self.detector.detect(samples, DETECTABLE).map(|(code, _)| code)
    }
}

fn load_pack(dir: &Path, file: &str, threads: usize) -> Result<Models, String> {
    let mut models = Models::load_file(dir.join(file), dir.join(TINYASR_VAD_FILE))
        .map_err(|e| format!("TinyASR engine failed to load {file}: {e}"))?;
    models.set_threads(threads);
    Ok(models)
}

/// The language identifier, with a VAD so that it hears the speech and not the silence.
fn load_detector(dir: &Path, threads: usize) -> Result<lid::Model, String> {
    let fail = |e: &str| format!("TinyASR engine failed to load the language detector: {e}");
    let mut detector = lid::Model::from_file(dir.join(TINYASR_LID_FILE)).map_err(fail)?;
    let vad = std::fs::read(dir.join(TINYASR_VAD_FILE)).map_err(|e| fail(&e.to_string()))?;
    detector.set_vad(&vad).map_err(fail)?;
    detector.set_threads(threads);
    Ok(detector)
}

fn thread_count(available: usize) -> usize {
    available.clamp(1, MAX_THREADS)
}

fn recognize(
    models: &Models,
    language: &str,
    audio: &[f32],
    phrases: &[&str],
    beam: usize,
) -> Result<String, String> {
    let mut transcription = Transcription::new(models, language, beam)
        .map_err(|e| format!("TinyASR engine failed: {e}"))?;
    transcription.set_context_phrases(phrases, DEFAULT_CONTEXT_SCORE);
    transcription.push(audio);
    transcription.finish();
    let words: Vec<Word> = transcription.flatten().collect();
    Ok(join_words(&words))
}

/// Upstream's beam search sometimes returns nothing where greedy decoding hears the words
/// (issues #160 and #165), so an empty result gets one greedy pass.
fn with_greedy_retry(
    mut decode: impl FnMut(usize) -> Result<String, String>,
) -> Result<String, String> {
    let text = decode(DEFAULT_BEAM)?;
    if text.is_empty() {
        decode(1)
    } else {
        Ok(text)
    }
}

/// A clip of a word or two comes back as "Sim...": the model reads the abrupt end as a
/// speaker trailing off, and dictated text must not carry that into the focused app.
fn without_trailing_ellipsis(text: String) -> String {
    let trimmed = text.trim_end_matches('…');
    let trimmed = trimmed.strip_suffix("...").unwrap_or(trimmed);
    trimmed.to_string()
}

fn pad_with_silence(samples: &[f32]) -> Vec<f32> {
    let mut audio = vec![0.0; LEAD_SILENCE];
    audio.extend_from_slice(samples);
    audio.resize(audio.len() + TAIL_SILENCE, 0.0);
    audio
}

/// The dictionary's bias prompt (`dictionary::build_bias_prompt`) as TinyASR's phrases.
fn bias_phrases(bias: Option<&str>) -> Vec<&str> {
    bias.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|phrase| !phrase.is_empty())
        .collect()
}

/// A `join` word is written against the one before it (a syllable or a character).
fn join_words(words: &[Word]) -> String {
    let mut text = String::new();
    for word in words {
        if !text.is_empty() && !word.join {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
    text
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::cleanup::{lang_from_code, Lang};
    use crate::stt_catalog::TINYASR_LANGUAGES;

    #[test]
    fn each_language_has_one_pack() {
        for code in ["pt", "es", "it"] {
            assert_eq!(pack_for(code), Some(Pack::Latin), "{code}");
        }
        for code in ["en", "ru", "uk"] {
            assert_eq!(pack_for(code), Some(Pack::Cyrillic), "{code}");
        }
        assert_eq!(pack_for("pt-BR"), None);
        assert_eq!(pack_for("hi"), Some(Pack::Additional("hi-mr-ur.tzf")));
        assert_eq!(pack_for("zz"), None);
        assert!(TINYASR_LANGUAGES.iter().all(|code| pack_for(code).is_some()));
    }

    // With Automatic the detected code picks the cleanup rules (speech-to-text.md rule 5).
    #[test]
    fn detected_codes_select_the_cleanup_rules() {
        assert_eq!(lang_from_code("pt"), Lang::PtBr);
        assert_eq!(lang_from_code("en"), Lang::En);
        for code in ["es", "it", "ru", "uk"] {
            assert_eq!(lang_from_code(code), Lang::Other, "{code}");
        }
    }

    #[test]
    fn automatic_never_picks_a_cyrillic_language() {
        assert!(DETECTABLE.iter().all(|code| TINYASR_LANGUAGES.contains(code)));
        assert!(!DETECTABLE.contains(&"ru") && !DETECTABLE.contains(&"uk"));
    }

    #[test]
    fn a_trailing_ellipsis_is_dropped() {
        let clean = |text: &str| without_trailing_ellipsis(text.into());
        assert_eq!(clean("Sim..."), "Sim");
        assert_eq!(clean("Pode…"), "Pode");
        assert_eq!(clean("Tudo bem."), "Tudo bem.");
        assert_eq!(clean("Sim... pode."), "Sim... pode.");
    }

    #[test]
    fn threads_stay_between_one_and_four() {
        assert_eq!(thread_count(0), 1);
        assert_eq!(thread_count(2), 2);
        assert_eq!(thread_count(16), 4);
    }

    #[test]
    fn audio_gets_silence_on_both_edges() {
        let audio = pad_with_silence(&[1.0, -1.0]);
        assert_eq!(audio.len(), 8_000 + 2 + 4_800);
        assert!(audio[..8_000].iter().all(|&s| s == 0.0));
        assert_eq!(&audio[8_000..8_002], &[1.0, -1.0]);
        assert!(audio[8_002..].iter().all(|&s| s == 0.0));
    }

    #[test]
    fn bias_prompt_becomes_phrases() {
        assert_eq!(bias_phrases(Some("MIA, Tauri Studio,, ")), ["MIA", "Tauri Studio"]);
        assert!(bias_phrases(Some("  ")).is_empty());
        assert!(bias_phrases(None).is_empty());
    }

    fn word(text: &str, join: bool) -> Word {
        Word { text: text.into(), start: 0.0, end: 0.0, join }
    }

    #[test]
    fn words_are_spaced_unless_they_join() {
        let words = [word("Olá,", false), word("mun", false), word("do.", true)];
        assert_eq!(join_words(&words), "Olá, mundo.");
        assert_eq!(join_words(&[word("a", true)]), "a");
        assert_eq!(join_words(&[]), "");
    }

    #[test]
    fn only_an_empty_result_is_retried_greedy() {
        let mut beams = Vec::new();
        let text = with_greedy_retry(|beam| {
            beams.push(beam);
            Ok(if beam == 1 { "ok".into() } else { String::new() })
        });
        assert_eq!(text.as_deref(), Ok("ok"));
        assert_eq!(beams, [DEFAULT_BEAM, 1]);
        let mut calls = 0;
        let kept = with_greedy_retry(|_| {
            calls += 1;
            Ok("done".into())
        });
        assert_eq!((kept.as_deref(), calls), (Ok("done"), 1));
    }

    /// Speak `text` with the macOS `say` command and return it as 16 kHz mono samples.
    #[cfg(target_os = "macos")]
    pub(crate) fn spoken(voice: &str, text: &str) -> Vec<f32> {
        let path = std::env::temp_dir().join(format!("mia-say-{voice}-{}-{:?}.wav", std::process::id(), std::thread::current().id()));
        let status = std::process::Command::new("say")
            .args(["-v", voice, "--data-format=LEI16@16000", "-o"])
            .arg(&path)
            .arg(text)
            .status()
            .unwrap();
        assert!(status.success(), "say failed for {voice}");
        let wav = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        wav_samples(&wav)
    }

    /// The `data` chunk of a 16-bit WAV.
    #[cfg(target_os = "macos")]
    fn wav_samples(wav: &[u8]) -> Vec<f32> {
        let mut at = 12;
        while at + 8 <= wav.len() {
            let size = u32::from_le_bytes(wav[at + 4..at + 8].try_into().unwrap()) as usize;
            if &wav[at..at + 4] == b"data" {
                return wav[at + 8..(at + 8 + size).min(wav.len())]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&s| f32::from(i16::from_le_bytes(s)) / 32_768.0)
                    .collect();
            }
            at += 8 + size + size % 2;
        }
        panic!("no data chunk");
    }

    // Real recognition: `MIA_TINYASR_DIR=<folder with the 4 unpacked files> cargo test
    // tinyasr_really_transcribes -- --ignored --nocapture`.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "needs the downloaded model files"]
    fn tinyasr_really_transcribes() {
        let dir = std::env::var("MIA_TINYASR_DIR").expect("set MIA_TINYASR_DIR");
        let started = std::time::Instant::now();
        let engine = Engine::load(Path::new(&dir)).unwrap();
        eprintln!("loaded in {:?}", started.elapsed());
        let cases = [
            (
                "Luciana",
                "pt",
                "Bom dia, hoje eu preciso enviar o relatório para a equipe.",
                "relatório",
            ),
            (
                "Samantha",
                "en",
                "Good morning, today I need to send the report to the team.",
                "report",
            ),
        ];
        for (voice, code, said, keyword) in cases {
            let audio = spoken(voice, said);
            let seconds = audio.len() as f32 / SAMPLE_RATE as f32;
            for language in [Some(code), None] {
                let started = std::time::Instant::now();
                let heard = engine.transcribe(&audio, language, Some("MIA, Tauri")).unwrap();
                eprintln!(
                    "{voice} {seconds:.1}s language={language:?} detected={:?} in {:?}: {}",
                    heard.language,
                    started.elapsed(),
                    heard.text
                );
                assert!(heard.text.to_lowercase().contains(keyword), "{}", heard.text);
                assert_eq!(heard.language.as_deref(), language.is_none().then_some(code));
            }
        }
        let silence = engine.transcribe(&vec![0.0; 16_000], None, None).unwrap();
        assert_eq!(silence.text, "");
        assert_eq!(engine.transcribe(&vec![0.0; 16_000], Some("pt"), None).unwrap().text, "");
    }
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires unpacked base and Hindi packs plus macOS Lekha"]
    fn tinyasr_hindi() {
        let dir = std::env::var("MIA_TINYASR_DIR").unwrap();
        let engine = Engine::load(Path::new(&dir)).unwrap();
        let speech = spoken("Lekha", "नमस्ते आज मौसम बहुत अच्छा है और मैं अपने दोस्तों के साथ बाजार जा रहा हूँ");
        let heard = engine.transcribe(&speech, Some("hi"), None).unwrap();
        eprintln!("{}", heard.text);
        assert!(heard.text.contains("मौसम"));
    }
}
