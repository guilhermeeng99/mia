//! Which rule set a transcript calls for, for an engine that names no language (Cohere,
//! speech-to-text.md Rule 15). Only words that exist in one language count: a wrong guess
//! would delete real words as fillers, so no evidence means language-neutral cleanup.

use super::Lang;

/// Words that are Portuguese and nothing else among Cohere's languages.
const PT: &[&str] = &[
    "não", "você", "vocês", "é", "uma", "ele", "ela", "eles", "seu", "até", "há", "estão",
    "muito", "obrigado", "obrigada", "então", "também", "isso", "vírgula", "são", "com", "olá",
    "meu", "minha", "agora", "depois", "ainda", "pra",
];

/// Words that are English and nothing else among Cohere's languages.
const EN: &[&str] = &[
    "the", "and", "you", "with", "that", "this", "what", "have", "please", "comma", "hello",
    "i'm", "it's", "don't", "can't", "your", "they", "would", "about", "from", "are", "there",
    "which", "when", "their", "been", "were", "because", "many",
];

pub fn guess_lang(text: &str) -> Lang {
    let lower = text.to_lowercase().replace('’', "'");
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphabetic() && c != '\'')
        .filter(|w| !w.is_empty())
        .collect();
    let pt = words.iter().filter(|w| is_portuguese(w)).count();
    let en = words.iter().filter(|w| EN.contains(w)).count();
    match pt.cmp(&en) {
        std::cmp::Ordering::Greater => Lang::PtBr,
        std::cmp::Ordering::Less => Lang::En,
        std::cmp::Ordering::Equal => Lang::Other,
    }
}

fn is_portuguese(word: &str) -> bool {
    PT.contains(&word) || word.ends_with("ção") || word.ends_with("ções")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_dictations_are_recognised() {
        assert_eq!(guess_lang("Olá, mundo vírgula tudo bem"), Lang::PtBr);
        assert_eq!(guess_lang("A reunião foi remarcada, não esqueça."), Lang::PtBr);
        assert_eq!(guess_lang("Hello comma world."), Lang::En);
        assert_eq!(guess_lang("I think that’s what they want"), Lang::En);
    }

    #[test]
    fn other_languages_and_no_evidence_stay_neutral() {
        for text in [
            "Él sabe que no está en casa, eh.",
            "Je ne sais pas, mais c'est une bonne idée.",
            "Non so se questo sia il tipo giusto.",
            "Ich weiß nicht, was das ist.",
            "Dat is niet de bedoeling of wel.",
            "Il est né en Inde.",
            "Esse sono le mie.",
            "Ok.",
            "",
        ] {
            assert_eq!(guess_lang(text), Lang::Other, "{text}");
        }
    }
}
