//! Only the separate MIA Dev bundle may fan one recording out to other engines.
use crate::{
    settings::ModelSettings,
    stt::{self, SttState, Transcript},
    stt_catalog,
};
use tauri::AppHandle;

const DEV: &str = "com.guilhermeeng99.mia.dev";

fn selection<'a>(bundle: &str, settings: &'a ModelSettings) -> Vec<&'a str> {
    let mut ids = vec![settings.model.as_str()];
    if bundle == DEV {
        ids.extend(settings.comparison_models.iter().map(String::as_str));
    }
    ids
}

fn label(id: &str) -> &str {
    match id {
        "cohere-transcribe-2" => "Cohere 2",
        "cohere-transcribe-2-nano" => "Cohere 2 Nano",
        "large-v3-turbo" => "Whisper Large v3 Turbo",
        "tinyasr" => "TinyASR",
        _ => id,
    }
}

pub struct Output {
    pub text: String,
    pub language: Option<String>,
    pub words: u64,
}

type Recognition = Result<Transcript, String>;

/// Join by selection order even when a smaller model finishes first.
fn recognize_all(ids: &[&str], run: impl Fn(&str) -> Recognition + Sync) -> Vec<Recognition> {
    if let [id] = ids {
        return vec![run(id)];
    }
    std::thread::scope(|scope| {
        let handles: Vec<_> = ids.iter().map(|id| scope.spawn(|| run(id))).collect();
        handles
            .into_iter()
            .map(|task| {
                task.join()
                    .unwrap_or_else(|_| Err("speech worker stopped".into()))
            })
            .collect()
    })
}

fn assemble(
    ids: &[&str],
    results: Vec<Recognition>,
    clean: impl Fn(&Transcript) -> String,
) -> Result<Output, String> {
    let mut first_error = None;
    let mut language = None;
    let texts: Vec<_> = results
        .into_iter()
        .map(|result| match result {
            Ok(heard) => {
                let text = clean(&heard);
                if language.is_none() && !text.trim().is_empty() {
                    language = heard.language;
                }
                text
            }
            Err(error) => {
                first_error.get_or_insert(error);
                String::new()
            }
        })
        .collect();
    let first = texts.iter().find(|s| !s.trim().is_empty());
    if first.is_none() {
        if let Some(error) = first_error {
            return Err(error);
        }
    }
    let words = first.map_or(0, |text| crate::stats::count_words(text));
    let text = if ids.len() == 1 || first.is_none() {
        first.cloned().unwrap_or_default()
    } else {
        ids.iter()
            .zip(texts)
            .map(|(id, text)| {
                let line = if text.trim().is_empty() {
                    "—"
                } else {
                    text.trim()
                };
                format!("{}: {line}", label(id))
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    Ok(Output {
        text,
        language,
        words,
    })
}

pub fn transcribe(
    app: &AppHandle,
    root: &SttState,
    settings: &ModelSettings,
    samples: &[f32],
    language: Option<&str>,
    bias: &str,
    clean: impl Fn(&Transcript) -> String,
) -> Result<Output, String> {
    let ids = selection(&app.config().identifier, settings);
    let results = recognize_all(&ids, |id| {
        let extra = if id == settings.model {
            None
        } else {
            Some(root.comparison(id)?)
        };
        let state = extra.as_deref().unwrap_or(root);
        let prompt = (!bias.is_empty() && stt_catalog::model_supports_bias(id)).then_some(bias);
        stt::recognize_model(app, state, id, samples, language, prompt)
    });
    assemble(&ids, results, clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(text: &str) -> Recognition {
        Ok(Transcript {
            text: text.into(),
            language: None,
        })
    }

    #[test]
    fn only_dev_compares_and_settings_deduplicate() {
        let mut s = crate::settings::Settings::default();
        s.model.model = "tinyasr".into();
        s.model.comparison_models = [
            "tinyasr",
            "bad",
            "cohere-transcribe-2",
            "cohere-transcribe-2",
        ]
        .map(str::to_string)
        .to_vec();
        let model = crate::settings::validate(s).model;
        assert_eq!(selection(DEV, &model), ["tinyasr", "cohere-transcribe-2"]);
        assert_eq!(selection("com.guilhermeeng99.mia", &model), ["tinyasr"]);
    }

    #[test]
    fn parallel_output_is_ordered_and_counts_only_one_utterance() {
        let ids = ["tinyasr", "cohere-transcribe-2", "cohere-transcribe-2-nano"];
        let results = recognize_all(&ids, |id| heard(label(id)));
        let out = assemble(&ids, results, |r| r.text.to_lowercase()).unwrap();
        assert_eq!(
            out.text,
            "TinyASR: tinyasr\nCohere 2: cohere 2\nCohere 2 Nano: cohere 2 nano"
        );
        assert_eq!(out.words, 1);
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "needs installed TinyASR and both Cohere models in MIA_DEV_DATA"]
    fn three_local_models_share_one_clip() {
        let dir = std::path::PathBuf::from(std::env::var("MIA_DEV_DATA").unwrap());
        let samples = crate::tinyasr_engine::tests::spoken(
            "Luciana",
            "Bom dia, hoje eu preciso enviar o relatório para a equipe.",
        );
        let ids = ["tinyasr", "cohere-transcribe-2", "cohere-transcribe-2-nano"];
        let results = recognize_all(&ids, |id| stt::compare_test_clip(&dir, id, &samples));
        let out = assemble(&ids, results, |heard| heard.text.clone()).unwrap();
        eprintln!("{}", out.text);
        assert_eq!(out.text.lines().count(), 3);
        assert_eq!(out.text.to_lowercase().matches("relatório").count(), 3);
    }

    #[test]
    fn silence_failure_and_single_model() {
        let ids = ["tinyasr", "cohere-transcribe-2"];
        let clean = |r: &Transcript| r.text.clone();
        assert_eq!(
            assemble(&ids, vec![heard(" "), heard("")], clean)
                .unwrap()
                .text,
            ""
        );
        assert!(assemble(&ids, vec![heard(""), Err("error".into())], clean).is_err());
        assert_eq!(
            assemble(&ids, vec![Err("error".into()), heard("Oi")], clean)
                .unwrap()
                .text,
            "TinyASR: —\nCohere 2: Oi"
        );
        assert_eq!(
            assemble(&ids[..1], vec![heard("Oi")], clean).unwrap().text,
            "Oi"
        );
    }
}
