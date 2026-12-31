//! Deterministic, always-on text cleanup — the fidelity-safe first tier of MIA's
//! text intelligence (ADR-008, Phase 1). Pure string→string: it removes filler
//! words, substitutes spoken punctuation ("ponto" → `.`), collapses stutters,
//! normalizes whitespace, and fixes sentence-case — **without a model** and
//! **without ever inventing content**. Every stage is a pure function with
//! `#[cfg(test)]` coverage. See `docs/specs/text-cleanup.md`.

mod guess;
mod pause;
pub use guess::guess_lang;

use std::sync::OnceLock;

use regex::Regex;

use pause::Pause;

/// Detected or user-forced language, selecting the rule set. `Other` gets only
/// the language-agnostic core (whitespace + sentence-case).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    PtBr,
    En,
    Other,
}

/// Map an STT language to a rule set: a code ("pt", "en-US"), or the English name that
/// whisper-server gives a language it detected ("portuguese").
pub fn lang_from_code(code: &str) -> Lang {
    match code.to_lowercase().as_str() {
        "pt" | "pt-br" | "pt_br" | "por" | "pt-pt" | "portuguese" => Lang::PtBr,
        "en" | "en-us" | "en_us" | "en-gb" | "eng" | "english" => Lang::En,
        _ => Lang::Other,
    }
}

/// Which cleanup stages are enabled. Mirrors the toggles in the Settings/Hub
/// window (see `docs/specs/settings.md`); defaults match the spec's §4.
#[derive(Clone, Debug)]
pub struct CleanupOptions {
    pub remove_fillers: bool,
    pub spoken_punctuation: bool,
    pub collapse_repeats: bool,
    pub fix_capitalization: bool,
    pub normalize_numbers: bool,
    pub ensure_trailing_period: bool,
    /// User-added stoplist entries (lowercased, whole-token); always removed.
    pub extra_fillers: Vec<String>,
    /// User allow-list; never stripped, overrides the built-in stoplist.
    pub keep_fillers: Vec<String>,
}

impl Default for CleanupOptions {
    fn default() -> Self {
        Self {
            remove_fillers: true,
            spoken_punctuation: true,
            collapse_repeats: true,
            fix_capitalization: true,
            normalize_numbers: true,
            ensure_trailing_period: false,
            extra_fillers: Vec::new(),
            keep_fillers: Vec::new(),
        }
    }
}

/// The single public entry point: raw transcript → polished text. Pure, total,
/// infallible (Rule 9). Empty/whitespace-only input → "". Stages run in the
/// fixed order below; given identical inputs the output is byte-for-byte equal.
pub fn clean(text: &str, lang: Lang, opts: &CleanupOptions) -> String {
    if text.trim().is_empty() {
        return String::new();
    }
    let mut s = text.to_string();
    if opts.spoken_punctuation {
        s = per_line(&s, |line| substitute_spoken_punctuation(line, lang));
    }
    if opts.remove_fillers {
        s = per_line(&s, |line| remove_fillers(line, lang, opts));
    }
    if opts.collapse_repeats {
        s = per_line(&s, |line| collapse_repeats(line, lang));
    }
    s.retain(|c| c != DICTATED);
    if opts.normalize_numbers {
        s = normalize_numbers(&s, lang);
    }
    s = normalize_whitespace(&s); // always on (Rule 4)
    if opts.fix_capitalization {
        s = fix_capitalization(&s, lang);
    }
    if opts.ensure_trailing_period {
        s = ensure_trailing_period(&s);
    }
    if s.trim().is_empty() {
        return String::new();
    }
    s
}

/// Run a word-by-word stage on each line by itself. Those stages split on whitespace, so
/// on the whole text they would swallow its line breaks.
fn per_line(s: &str, stage: impl Fn(&str) -> String) -> String {
    s.split('\n').map(stage).collect::<Vec<_>>().join("\n")
}

// ─────────────────────────────────────────────────────────────────────────────
// Rule 1 — Spoken-punctuation substitution
// ─────────────────────────────────────────────────────────────────────────────

/// How a recognized punctuation word renders, with its spacing semantics.
#[derive(Clone, Copy, Debug)]
enum Punct {
    /// Hugs the previous word; a space follows. `. , ; : ? ! …`
    Trailing(&'static str),
    /// Space before, hugs the next token. `(` `"`(open)
    Open(&'static str),
    /// Hugs the previous token; a space follows. `)` `"`(close)
    Close(&'static str),
    /// Spaces on both sides. `—` `-`
    Spaced(&'static str),
    /// A line/paragraph break; no surrounding spaces. `\n` `\n\n`
    Break(&'static str),
}

enum Piece<'a> {
    Word(&'a str),
    P(Punct),
}

/// What it takes for the words of a sign to count as dictated, and not as part of the
/// sentence. Whisper decides most of it: it usually sets a dictated sign off from the words
/// around it ("today, period."), but not always ("it is ready new line I will send it").
#[derive(Clone, Copy, PartialEq, Debug)]
enum Proof {
    /// The words are enough: "question mark" is hardly ever anything else.
    Words,
    /// The words are enough until Whisper closes them with a sign of its own. Then they
    /// may just end the sentence ("our new line.", "separated by comma."), so they must
    /// be set off on both sides.
    Unclosed,
    /// Ordinary words as often as not ("the trial period", "o ponto de ônibus"): they must
    /// be set off, or end the utterance with no sign after them.
    SetOff,
}

/// Per-language spoken-punctuation map, ordered **longest phrase first** so the
/// first match wins (`ponto e vírgula` before `ponto`, `novo parágrafo` before
/// `nova linha`). Whole-token, case-insensitive matching (Rule 1).
fn punctuation_map(lang: Lang) -> &'static [(&'static str, Punct, Proof)] {
    use Proof::{SetOff, Unclosed, Words};
    const PT: &[(&str, Punct, Proof)] = &[
        ("ponto de interrogação", Punct::Trailing("?"), Words),
        ("ponto de exclamação", Punct::Trailing("!"), Words),
        ("ponto e vírgula", Punct::Trailing(";"), Unclosed),
        ("dois pontos", Punct::Trailing(":"), SetOff),
        ("novo parágrafo", Punct::Break("\n\n"), Unclosed),
        ("nova linha", Punct::Break("\n"), Unclosed),
        ("abre parênteses", Punct::Open("("), Words),
        ("fecha parênteses", Punct::Close(")"), Words),
        ("abre aspas", Punct::Open("\""), Words),
        ("fecha aspas", Punct::Close("\""), Words),
        ("ponto", Punct::Trailing("."), SetOff),
        ("vírgula", Punct::Trailing(","), Unclosed),
        ("virgula", Punct::Trailing(","), Unclosed),
        ("interrogação", Punct::Trailing("?"), Words),
        ("exclamação", Punct::Trailing("!"), Words),
        ("reticências", Punct::Trailing("…"), Words),
        ("travessão", Punct::Spaced("—"), Unclosed),
        ("hífen", Punct::Spaced("-"), Unclosed),
    ];
    const EN: &[(&str, Punct, Proof)] = &[
        ("exclamation mark", Punct::Trailing("!"), Words),
        ("exclamation point", Punct::Trailing("!"), Words),
        ("question mark", Punct::Trailing("?"), Words),
        ("full stop", Punct::Trailing("."), Words),
        ("new paragraph", Punct::Break("\n\n"), Unclosed),
        ("new line", Punct::Break("\n"), Unclosed),
        ("open parenthesis", Punct::Open("("), Words),
        ("close parenthesis", Punct::Close(")"), Words),
        ("open paren", Punct::Open("("), Words),
        ("close paren", Punct::Close(")"), Words),
        ("open quote", Punct::Open("\""), Words),
        ("close quote", Punct::Close("\""), Words),
        ("period", Punct::Trailing("."), SetOff),
        ("comma", Punct::Trailing(","), Unclosed),
        ("semicolon", Punct::Trailing(";"), Unclosed),
        ("colon", Punct::Trailing(":"), Unclosed),
        ("ellipsis", Punct::Trailing("…"), Words),
        ("dash", Punct::Spaced("—"), SetOff),
        ("hyphen", Punct::Spaced("-"), Unclosed),
    ];
    match lang {
        Lang::PtBr => PT,
        Lang::En => EN,
        Lang::Other => &[],
    }
}

/// True when the `words` phrase matches `tokens` starting at `i`, comparing each
/// token through `norm`. Shared by spoken-punctuation and filler scanning so both
/// stay whole-token and single-level (the caller `continue`s on a hit).
fn phrase_matches_at(tokens: &[&str], i: usize, words: &[&str], norm: impl Fn(&str) -> String) -> bool {
    i + words.len() <= tokens.len() && words.iter().enumerate().all(|(k, w)| norm(tokens[i + k]) == *w)
}

/// Signs that Whisper writes by itself, also around a dictated one: "today, period."
const SIGNS: [char; 8] = ['.', ',', ';', ':', '?', '!', '…', DICTATED];
const SENTENCE_END: [char; 4] = ['.', '?', '!', '…'];
/// What can stand after the sign that ends a sentence.
const CLOSING: [char; 6] = ['"', '”', '’', '\'', ')', '»'];
/// Follows a comma the user dictated until the fillers are gone, so that it is not taken for
/// the pause around one. A private-use character: no speech engine writes it.
const DICTATED: char = '\u{E000}';

fn without_sign(token: &str) -> &str {
    token.trim_end_matches(SIGNS)
}

/// Does `words` start at `tokens[i]`? Whisper may have closed the phrase with a sign of
/// its own ("Question mark."), but a sign between its words makes it another phrase.
fn closed_phrase_at(tokens: &[&str], i: usize, words: &[&str]) -> bool {
    phrase_matches_at(tokens, i, words, |t| without_sign(t).to_lowercase())
        && tokens[i..i + words.len() - 1].iter().all(|t| !t.ends_with(SIGNS))
}

/// Words that no clause ends with, so what follows one is a noun and not a sign:
/// "a nova linha", "the question mark", "separados por vírgula".
fn leads_to_noun(word: &str, lang: Lang) -> bool {
    const PT: &[&str] = &[
        "a", "o", "as", "os", "um", "uma", "uns", "umas", "à", "às", "ao", "aos", "da", "do",
        "das", "dos", "na", "no", "nas", "nos", "num", "numa", "pela", "pelo", "pelas", "pelos",
        "por", "com", "de", "em", "sem", "para", "entre", "sobre",
    ];
    const EN: &[&str] =
        &["a", "an", "the", "my", "your", "our", "their", "its", "every", "another"];
    match lang {
        Lang::PtBr => PT.contains(&word),
        Lang::En => EN.contains(&word),
        Lang::Other => false,
    }
}

/// Words that lead to a noun more often than they end a clause: "this new line", "nesse
/// ponto". Asked only of the phrases that are also ordinary words.
fn may_lead_to_noun(word: &str, lang: Lang) -> bool {
    const PT: &[&str] = &[
        "meu", "minha", "seu", "sua", "nosso", "nossa", "este", "esta", "esse", "essa", "aquele",
        "aquela", "deste", "desta", "desse", "dessa", "daquele", "daquela", "neste", "nesta",
        "nesse", "nessa", "naquele", "naquela", "cada", "outro", "outra", "algum", "alguma",
        "qualquer", "nenhum", "nenhuma",
    ];
    const EN: &[&str] = &[
        "his", "her", "this", "that", "these", "those", "each", "any", "no", "one", "by", "with",
        "without", "of", "from", "in", "for", "during", "brand", "whole", "entire", "latest",
        "which", "whose", "some", "two", "three",
    ];
    match lang {
        Lang::PtBr => PT.contains(&word),
        Lang::En => EN.contains(&word) || word.ends_with("'s") || word.ends_with("’s"),
        Lang::Other => false,
    }
}

/// Words that stand between an article and one of these nouns: "a big question mark",
/// "a segunda vírgula". On their own they prove nothing ("what is next question mark").
fn describes_noun(word: &str, lang: Lang) -> bool {
    const PT: &[&str] = &[
        "grande", "enorme", "baita", "pequeno", "pequena", "primeiro", "primeira", "segundo",
        "segunda", "terceiro", "terceira", "último", "última", "próximo", "próxima", "novo",
        "nova", "único", "única", "mesmo", "mesma", "simples", "verdadeiro", "verdadeira",
    ];
    const EN: &[&str] = &[
        "big", "huge", "giant", "large", "real", "little", "small", "tiny", "only", "missing",
        "extra", "stray", "matching", "trailing", "leading", "sudden", "complete", "single", "simple", "final",
        "first", "second", "third", "last", "next", "previous", "new", "brand", "whole", "entire",
        "oxford", "serial", "wrong",
    ];
    match lang {
        Lang::PtBr => PT.contains(&word),
        Lang::En => EN.contains(&word),
        Lang::Other => false,
    }
}

/// A phrase and the next word that together are something else than a sign.
const COMPOUNDS: &[(&str, &[&str])] = &[
    ("new line", &["of", "item", "items", "manager", "character", "characters"]),
    ("nova linha", &["de", "da", "do"]),
    ("colon", &["cancer", "surgery", "polyps", "problems", "screening"]),
    ("comma", &["separated"]),
    ("open quote", &["number", "request", "requests"]),
    ("close quote", &["number", "request", "requests"]),
];

/// The phrase of `punctuation_map` found at `tokens[i..end]`, with what the guards ask.
struct Spoken<'a> {
    tokens: &'a [&'a str],
    i: usize,
    end: usize,
    phrase: &'static str,
    punct: Punct,
    proof: Proof,
}

impl<'a> Spoken<'a> {
    fn at(tokens: &'a [&'a str], i: usize, lang: Lang) -> Option<Self> {
        punctuation_map(lang).iter().find_map(|&(phrase, punct, proof)| {
            let words: Vec<&str> = phrase.split(' ').collect();
            closed_phrase_at(tokens, i, &words)
                .then(|| Spoken { tokens, i, end: i + words.len(), phrase, punct, proof })
        })
    }

    /// The word `back` places before the phrase, or "".
    fn before(&self, back: usize) -> &'a str {
        self.i.checked_sub(back).map_or("", |at| self.tokens[at])
    }

    /// The same, not counting the hesitations between them: in "on her, um, period" the word
    /// before "period" is "her".
    fn led_by(&self, back: usize, lang: Lang) -> String {
        let hesitations: &[&str] = match lang {
            Lang::PtBr => &["hum", "eh", "ah", "hã", "ahn", "uh"], // "um" is an article
            _ => &["um", "uh", "er", "erm", "hmm", "eh", "ah"],
        };
        const ASIDES: &[&str] =
            &["like", "you know", "i mean", "tipo", "né", "sabe", "assim", "actually", "basically", "é"];
        let plain = |at: usize| without_sign(self.tokens[at]).to_lowercase();
        let mut at = self.i;
        let mut paused = false; // the comma of the pause is none of the sentence
        for step in 0..back {
            loop {
                let Some(last) = at.checked_sub(1) else {
                    return String::new();
                };
                let word = plain(last);
                let pair = last.checked_sub(1).map(|first| format!("{} {word}", plain(first)));
                let aside = self.tokens[last].ends_with(',');
                at = match pair {
                    Some(pair) if aside && ASIDES.contains(&pair.as_str()) => last - 1,
                    _ if hesitations.contains(&word.as_str()) => last,
                    _ if aside && ASIDES.contains(&word.as_str()) => last,
                    _ => break,
                };
                paused = true;
            }
            at -= 1;
            if step + 1 < back {
                paused = false;
            }
        }
        let word = self.tokens[at].to_lowercase();
        if paused { word.trim_end_matches(',').to_string() } else { word }
    }

    /// The sign that Whisper glued to the phrase, or "".
    fn closing(&self) -> &'a str {
        let last = self.tokens[self.end - 1];
        &last[without_sign(last).len()..]
    }

    /// Is the phrase a noun of the sentence, judging by the words around it?
    fn is_noun(&self, lang: Lang) -> bool {
        // "The open quote best close quote player" quotes a word right after the article.
        if self.is_paired(lang) {
            return self.is_compound();
        }
        let before = self.led_by(1, lang);
        // "Um vírgula cinco" is a number: as a noun it would be "uma vírgula".
        if before == "um" && matches!(self.phrase, "vírgula" | "virgula") {
            return false;
        }
        // "I like this comma but" is common, "I like this new line but" is not.
        let ordinary = self.proof == Proof::SetOff
            || matches!(self.punct, Punct::Break(_))
            || self.phrase == "colon"
            || (self.proof == Proof::Unclosed && (lang == Lang::PtBr || before == "by"));
        leads_to_noun(&before, lang)
            || (ordinary && may_lead_to_noun(&before, lang))
            || self.is_described(lang)
            || self.is_compound()
    }

    /// Is this one half of a dictated pair of quotes or brackets? Not in "it needs an open
    /// parenthesis", nor where both are nouns: "an open quote and a close quote".
    fn is_paired(&self, lang: Lang) -> bool {
        const REACH: usize = 200; // words, to stay fast in a long text
        let (opens, glyph) = match self.punct {
            Punct::Open(glyph) => (true, if glyph == "(" { ")" } else { glyph }),
            Punct::Close(glyph) => (false, if glyph == ")" { "(" } else { glyph }),
            _ => return false,
        };
        let other_half = |i: usize| {
            Self::at(self.tokens, i, lang).filter(|s| match s.punct {
                Punct::Open(g) => !opens && g == glyph,
                Punct::Close(g) => opens && g == glyph,
                _ => false,
            })
        };
        let other = if opens {
            (self.end..self.tokens.len().min(self.end + REACH)).find_map(other_half)
        } else {
            (self.i.saturating_sub(REACH)..self.i).rev().find_map(other_half)
        };
        other.is_some_and(|s| !leads_to_noun(&s.led_by(1, lang), lang) && !s.is_described(lang))
    }

    /// "The only real question mark": an article, then nothing but words that describe.
    fn is_described(&self, lang: Lang) -> bool {
        let word = |back: usize| self.led_by(back, lang);
        let article = (1..=self.i).find(|&back| !describes_noun(&word(back), lang));
        article.is_some_and(|back| {
            back > 1 && (leads_to_noun(&word(back), lang) || may_lead_to_noun(&word(back), lang))
        })
    }

    fn is_compound(&self) -> bool {
        let next = self.tokens.get(self.end).map_or("", |t| without_sign(t)).to_lowercase();
        let known = COMPOUNDS.iter().find(|(phrase, _)| *phrase == self.phrase);
        self.closing().is_empty() && known.is_some_and(|(_, after)| after.contains(&next.as_str()))
    }

    /// "Period new line": a break, a quote or a bracket can follow a sign. Another sign
    /// cannot ("the trial period, question mark").
    fn sign_follows(&self, lang: Lang) -> bool {
        Self::at(self.tokens, self.end, lang).is_some_and(|next| next.opens_sentence())
    }

    /// A sentence can open with a break, a quote or a bracket. Another sign there is a word,
    /// unless Whisper closed it too ("It is ready. Comma. And").
    fn opens_sentence(&self) -> bool {
        matches!(self.punct, Punct::Break(_) | Punct::Open(_) | Punct::Close(_))
    }

    /// Did the user dictate this sign, or is it part of what they are saying? When unsure,
    /// it is not a sign and the words stay (Rule 1).
    fn is_dictated(&self, lang: Lang) -> bool {
        // "Qual é o seu ponto?" asks, and a period does not.
        let asked = matches!(self.punct, Punct::Trailing(".")) && self.closing().contains('?');
        if asked || self.is_noun(lang) {
            return false;
        }
        let first = self.i == 0;
        let last = self.end == self.tokens.len();
        let closed = !self.closing().is_empty();
        let before = self.before(1);
        let after_sentence = before.ends_with(SENTENCE_END) && !is_abbreviation(without_sign(before));
        let opening = first || (after_sentence && !closed);
        if opening && !self.opens_sentence() {
            return last; // the whole utterance is "Period."
        }
        let set_off = (first || self.before(1).ends_with(SIGNS)) && (closed || last);
        match self.proof {
            Proof::Words => true,
            Proof::Unclosed => !closed || set_off || self.sign_follows(lang),
            Proof::SetOff => set_off || (!closed && (last || self.sign_follows(lang))),
        }
    }

    /// "3 vírgula 14". With a sign of Whisper's around it ("dia 10, vírgula, 15 horas") the
    /// comma stands between two numbers instead.
    fn is_decimal(&self) -> bool {
        let digit = |c: char| c.is_ascii_digit();
        matches!(self.phrase, "vírgula" | "virgula")
            && self.closing().is_empty()
            && self.before(1).ends_with(digit)
            && self.tokens.get(self.end).is_some_and(|next| next.starts_with(digit))
    }
}

/// "p.m." and "etc." keep their period in front of a dictated sign.
fn is_abbreviation(word: &str) -> bool {
    word.eq_ignore_ascii_case("etc")
        || (word.contains('.')
            && word.split('.').all(|part| part.len() == 1 && part.chars().all(char::is_alphabetic)))
}

/// Drop the sign Whisper wrote where the speaker paused before dictating `punct`: any
/// sign gives way to a dictated one, and a comma to all the others but a quote.
fn absorb_sign_before(pieces: &mut Vec<Piece>, punct: Punct) {
    let Some(Piece::Word(word)) = pieces.last_mut() else {
        return;
    };
    let bare = without_sign(word);
    let keeps_period = is_abbreviation(bare) && word[bare.len()..].starts_with('.');
    *word = match punct {
        Punct::Trailing(g) if g != "." && keeps_period => &word[..bare.len() + 1],
        Punct::Trailing(_) => bare,
        Punct::Open("\"") => word,
        Punct::Open(_) | Punct::Close(_) | Punct::Spaced(_) | Punct::Break(_) => {
            word.trim_end_matches(',')
        }
    };
    if word.is_empty() {
        pieces.pop();
    }
}

/// Does the text so far end a sentence, with a sign of Whisper's or a dictated one?
fn ends_sentence(pieces: &[Piece]) -> bool {
    match pieces.last() {
        Some(Piece::Word(w)) => w.ends_with(SENTENCE_END),
        Some(Piece::P(Punct::Trailing(g))) => g.ends_with(SENTENCE_END),
        _ => false,
    }
}

fn push_sign<'a>(pieces: &mut Vec<Piece<'a>>, spoken: &Spoken<'a>) {
    if spoken.is_decimal() {
        pieces.push(Piece::Word(",")); // "3 , 14", for Rule 7 to join
        return;
    }
    absorb_sign_before(pieces, spoken.punct);
    let ended = ends_sentence(pieces);
    pieces.push(Piece::P(spoken.punct));
    let closing = spoken.closing();
    let keeps_closing = match spoken.punct {
        // It belongs to the sentence, `(like this).`, unless that ended inside: `"Bom dia."`
        Punct::Close(_) if closing != "," => !closing.is_empty() && !ended,
        Punct::Close(mark) => mark == "\"", // after a bracket it is only the pause
        _ => false,
    };
    if keeps_closing {
        pieces.push(Piece::Word(closing));
    }
}

/// Said without a pause, "amanhã ponto de interrogação" comes back from Whisper as
/// "amanhã.de interrogação": it turns the first word into the sign. Give the word back.
fn restore_ponto(s: &str) -> String {
    static GLUED: OnceLock<Option<Regex>> = OnceLock::new();
    re_replace(&GLUED, r"(?i)\. ?de (interrogação|exclamação)", s, " ponto de $1")
}

fn substitute_spoken_punctuation(s: &str, lang: Lang) -> String {
    let s = if lang == Lang::PtBr { restore_ponto(s) } else { s.to_string() };
    let tokens: Vec<&str> = s.split_whitespace().collect();
    let mut pieces: Vec<Piece> = Vec::with_capacity(tokens.len());
    let mut i = 0;
    while i < tokens.len() {
        let Some(spoken) = Spoken::at(&tokens, i, lang) else {
            pieces.push(Piece::Word(tokens[i]));
            i += 1;
            continue;
        };
        if spoken.is_dictated(lang) {
            push_sign(&mut pieces, &spoken);
        } else {
            // All of its words, or "a question mark" would leave "mark" to a shorter phrase.
            pieces.extend(tokens[i..spoken.end].iter().map(|t| Piece::Word(t)));
        }
        i = spoken.end;
    }
    join_pieces(&pieces)
}

/// Assemble pieces into a string applying each `Punct`'s spacing semantics.
/// Rough spacing is fine — `normalize_whitespace` (Rule 4) polishes afterwards.
fn join_pieces(pieces: &[Piece]) -> String {
    let mut out = String::new();
    // True when the next word/open should NOT get a leading space.
    let mut attach_next = true;
    for piece in pieces {
        match piece {
            Piece::Word(w) => {
                if !attach_next {
                    out.push(' ');
                }
                out.push_str(w);
                attach_next = false;
            }
            Piece::P(Punct::Trailing(g)) => {
                out.push_str(g);
                if matches!(*g, "," | "…") {
                    out.push(DICTATED);
                }
                attach_next = false;
            }
            Piece::P(Punct::Open(g)) => {
                if !attach_next {
                    out.push(' ');
                }
                out.push_str(g);
                attach_next = true;
            }
            Piece::P(Punct::Close(g)) => {
                out.push_str(g);
                attach_next = false;
            }
            Piece::P(Punct::Spaced(g)) => {
                if !attach_next {
                    out.push(' ');
                }
                out.push_str(g);
                attach_next = false;
            }
            Piece::P(Punct::Break(b)) => {
                out.push_str(b);
                attach_next = true;
            }
        }
    }
    out
}

// ─────────────────────────────────────────────────────────────────────────────
// Rule 2 — Filler-word removal (context-guarded)
// ─────────────────────────────────────────────────────────────────────────────

/// Full per-language filler stoplist (single words and phrases). Guarded entries
/// (also content words) are listed in `GUARDED` and only removed when clearly
/// acting as fillers.
fn filler_set(lang: Lang) -> &'static [&'static str] {
    const PT: &[&str] = &[
        "eh", "ah", "hum", "hã", "ahn", "é", "né", "sabe", "então", "tipo",
        "tipo assim", "assim", "meio que",
    ];
    const EN: &[&str] = &[
        "um", "uh", "er", "erm", "hmm", "like", "you know", "i mean",
        "kind of", "sort of", "basically", "actually",
    ];
    match lang {
        Lang::PtBr => PT,
        Lang::En => EN,
        Lang::Other => &[],
    }
}

/// Where a filler may be removed. Content-ambiguous words only go where they stand apart
/// from the sentence, with a sign of Whisper's on **both** sides: one comma proves nothing
/// ("meu irmão, que mora aqui, é médico"). Conservative: when unsure, keep (spec Rule 2).
#[derive(Clone, Copy, PartialEq, Debug)]
enum GuardKind {
    /// Unambiguous filler (um, uh, eh, ah …): anywhere.
    Always,
    /// Between commas: "it's, like, broken".
    Aside,
    /// Also at the start of a sentence, before a comma: "Actually, it works fine".
    AsideOrOpening,
    /// Also at the end of one: "ela é médica, né." Not in "né?", which asks something.
    AsideOrTag,
    /// Between commas, or at the start of a sentence with or without one (então).
    Opening,
}

fn guard_kind(phrase: &str) -> GuardKind {
    match phrase {
        "então" => GuardKind::Opening,
        "né" => GuardKind::AsideOrTag,
        "é" | "sabe" | "tipo" | "tipo assim" | "like" | "you know" | "i mean" | "basically"
        | "actually" => GuardKind::AsideOrOpening,
        "assim" | "meio que" | "kind of" | "sort of" => GuardKind::Aside,
        _ => GuardKind::Always,
    }
}

/// Strip leading/trailing non-alphanumeric (keep apostrophes) and lowercase —
/// for whole-token comparison.
fn norm_word(t: &str) -> String {
    t.trim_matches(|c: char| !(c.is_alphanumeric() || c == '\'')).to_lowercase()
}

/// Build the active filler phrases (built-in stoplist minus `keep`, plus user
/// `extra_fillers`), each as its lowercased words + guard, longest-first.
fn build_filler_phrases(lang: Lang, opts: &CleanupOptions) -> Vec<(Vec<String>, GuardKind)> {
    let keep: Vec<String> = opts.keep_fillers.iter().map(|w| w.to_lowercase()).collect();
    let mut phrases: Vec<(Vec<String>, GuardKind)> = Vec::new();
    for &f in filler_set(lang) {
        if !keep.iter().any(|k| k == f) {
            phrases.push((f.split(' ').map(str::to_string).collect(), guard_kind(f)));
        }
    }
    for f in &opts.extra_fillers {
        let fl = f.to_lowercase();
        if !fl.is_empty() && !keep.contains(&fl) {
            // User-added fillers are explicit → always removed.
            phrases.push((fl.split(' ').map(str::to_string).collect(), GuardKind::Always));
        }
    }
    phrases.sort_by_key(|p| std::cmp::Reverse(p.0.len())); // longest match first
    phrases
}

/// The guard decision: may the phrase that ends before `tokens[end]` go, given its `kind`?
/// `kept` is what is left of the text before it.
fn should_remove(kind: GuardKind, tokens: &[&str], end: usize, kept: &[String]) -> bool {
    let last = tokens[end - 1];
    let ends = end == tokens.len() || last.ends_with(SENTENCE_END);
    // "Actually, no." and "É, concordo." say something with it: more than a short answer
    // has to follow.
    let long = tokens[end..].iter().take(2).filter(|t| !t.ends_with(SENTENCE_END)).count() == 2
        && tokens.len() > end + 2;
    let opens = kept.last().is_none_or(|w| w.ends_with(SENTENCE_END));
    let after_comma = kept.last().is_some_and(|w| w.ends_with(','));
    let aside = after_comma && last.ends_with(',');
    match kind {
        GuardKind::Always => true,
        GuardKind::Aside => aside,
        GuardKind::AsideOrOpening => aside || (opens && last.ends_with(',') && long),
        GuardKind::AsideOrTag => aside || (after_comma && ends && !last.ends_with('?')),
        GuardKind::Opening => aside || (opens && !ends && (!last.ends_with(',') || long)),
    }
}

/// Two commas also surround a verb or an item of a list. `rest` is what follows the
/// phrase: "é, sem dúvida, o melhor", "comment, like, and subscribe", "marca, tipo, ano e cor".
/// "A Ana, que trabalha lá, sabe, mas" and "something you, um, like, let me know": the comma
/// before these is the end of a clause or the pause of another filler. In doubt they stay.
fn is_verb(phrase: &str, kept: &[String], after_filler: bool) -> bool {
    let Some((last, earlier)) = kept.split_last() else {
        return false;
    };
    let opening = earlier.iter().rposition(|w| w.ends_with(SIGNS)).map_or(0, |at| at + 1);
    match phrase {
        "sabe" => ["que", "quem"].contains(&norm_word(&kept[opening]).as_str()),
        "like" => after_filler && ["i", "you", "we", "they"].contains(&norm_word(last).as_str()),
        _ => false,
    }
}

fn belongs_to_sentence(phrase: &str, rest: &[&str]) -> bool {
    let and = |at: usize| rest.get(at).is_some_and(|w| ["and", "or", "e", "ou"].contains(w));
    let comma_within = |words: usize| rest.iter().take(words).any(|w| w.ends_with(','));
    match phrase {
        "é" => comma_within(4),
        "like" | "tipo" => and(0) || and(1) || comma_within(1),
        _ => false,
    }
}

/// "He is in the ER" is not a hesitation.
fn is_acronym(token: &str) -> bool {
    let letters = token.chars().filter(|c| c.is_alphabetic());
    letters.clone().count() > 1 && letters.clone().all(char::is_uppercase)
}

/// Hand the sign of a removed filler to the word before it: "it is ready, uh." → "it is
/// ready." With no sign to hand over, the end of the text loses its hanging comma.
fn hand_over_sign(kept: &mut [String], filler: &str, at_end: bool) {
    let Some(word) = kept.last_mut() else {
        return;
    };
    let sign = &filler[without_sign(filler).len()..];
    let hesitation = sign.starts_with("..") || sign.starts_with('…');
    let sign = if hesitation { "" } else { sign.trim_matches(',') };
    let dash = !word.contains(char::is_alphanumeric); // "I was thinking — um."
    if word.ends_with(SENTENCE_END) || dash || (sign.is_empty() && !at_end) {
        return;
    }
    let pause: &[char] = if sign.is_empty() { &[','] } else { &[',', ';', ':'] };
    *word = format!("{}{sign}", word.trim_end_matches(pause));
}

/// "iPhone", "eBay": the small letter is part of the name.
fn is_brand(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(char::is_lowercase) && chars.next().is_some_and(char::is_uppercase)
}

fn capitalized(word: &str) -> String {
    if is_brand(word.trim_start_matches(|c: char| !c.is_alphanumeric())) {
        return word.to_string();
    }
    let Some((at, first)) = word.char_indices().find(|(_, c)| c.is_alphanumeric()) else {
        return word.to_string();
    };
    format!("{}{}{}", &word[..at], first.to_uppercase(), &word[at + first.len_utf8()..])
}

fn remove_fillers(s: &str, lang: Lang, opts: &CleanupOptions) -> String {
    let phrases = build_filler_phrases(lang, opts);
    if phrases.is_empty() {
        return s.to_string();
    }
    let marked: Vec<&str> = s.split_whitespace().collect();
    let words: Vec<String> = marked.iter().map(|t| t.replace(DICTATED, "")).collect();
    let tokens: Vec<&str> = words.iter().map(String::as_str).collect();
    let mut kept: Vec<String> = Vec::with_capacity(tokens.len());
    let mut removed: Option<String> = None; // the filler just before `i`
    let mut dictated = false; // the user said the comma there, so it is no pause
    let mut capital = false; // that filler opened a sentence, and had its capital
    let mut i = 0;
    while i < tokens.len() {
        let filler = phrases.iter().find(|(words, kind)| {
            let refs: Vec<&str> = words.iter().map(String::as_str).collect();
            closed_phrase_at(&tokens, i, &refs)
                && !is_acronym(tokens[i])
                && !belongs_to_sentence(&words.join(" "), &tokens[i + words.len()..])
                && !is_verb(&words.join(" "), &kept, removed.is_some())
                && should_remove(*kind, &tokens, i + words.len(), &kept)
        });
        if let Some((words, _)) = filler {
            capital |= tokens[i].starts_with(char::is_uppercase)
                && kept.last().is_some_and(|w| w.trim_end_matches(CLOSING).ends_with(SENTENCE_END));
            i += words.len(); // drop the whole filler phrase
            hand_over_sign(&mut kept, tokens[i - 1], i == tokens.len());
            if marked[i - 1].contains(DICTATED) {
                dictated = true;
                let sign = if tokens[i - 1].ends_with('…') { '…' } else { ',' };
                if let Some(word) = kept.last_mut().filter(|w| !w.ends_with(SENTENCE_END)) {
                    *word = format!("{}{sign}", without_sign(word));
                }
            }
            removed = Some(words.join(" "));
            continue;
        }
        if let Some(word) = kept.last_mut().filter(|w| dictated && w.ends_with(',')) {
            word.push(DICTATED); // for the stages that follow
        }
        let pause = removed.take().filter(|_| !dictated);
        if pause.is_some_and(|f| Pause::new(&kept, &tokens[i..], &f).is_some_and(|p| p.runs_on(lang))) {
            if let Some(word) = kept.last_mut() {
                word.truncate(word.trim_end_matches(',').len());
            }
        }
        let opens = std::mem::take(&mut capital) && opts.fix_capitalization;
        kept.push(if opens { capitalized(tokens[i]) } else { tokens[i].to_string() });
        dictated = marked[i].contains(DICTATED);
        i += 1;
    }
    kept.join(" ")
}

// ─────────────────────────────────────────────────────────────────────────────
// Rule 3 — Stutter / repeat collapse
// ─────────────────────────────────────────────────────────────────────────────

/// `th-the` → `the` when the left part is a prefix of the right (a broken-word
/// stutter). Otherwise the token is unchanged.
///
/// `opens` says that the token stands at the start of a sentence. Elsewhere a single capital is
/// no stutter: "an S-shaped curve".
fn destutter_token(t: &str, opens: bool) -> String {
    // "Re-read", "no-nonsense", "ex-executive".
    const PREFIXES: &[&str] = &["re", "no", "non", "co", "pre", "ex", "sub", "anti", "semi", "multi"];
    const LETTERED: &[&str] = &["test", "tests", "table", "day", "shaped", "clamp", "clamps"]; // a t-test
    if let Some((l, r)) = t.split_once('-') {
        let word = without_sign(r);
        let letter = !opens && l.len() == 1 && l.starts_with(char::is_uppercase);
        if !l.is_empty()
            && !letter
            && !(l.len() == 1 && LETTERED.contains(&word.to_lowercase().as_str()))
            && l.len() < word.len()
            && !PREFIXES.contains(&l.to_lowercase().as_str())
            && l.chars().all(char::is_alphabetic)
            && word.chars().all(char::is_alphabetic)
            && word.to_lowercase().starts_with(&l.to_lowercase())
        {
            let opens = l.starts_with(char::is_uppercase);
            return if opens { capitalized(r) } else { r.to_string() };
        }
    }
    t.to_string()
}

fn collapse_repeats(s: &str, lang: Lang) -> String {
    // "555 555 1234" and "five five one" are numbers, not a stutter.
    const DIGITS: &[&str] = &[
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen",
        "nineteen", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
        "hundred", "thousand", "million", "dois", "duas", "três", "quatro", "cinco", "seis", "meia",
        "sete", "oito", "nove", "dez", "onze", "doze", "treze", "catorze", "quatorze", "quinze",
        "dezesseis", "dezessete", "dezoito", "dezenove", "vinte", "trinta", "quarenta", "cinquenta",
        "sessenta", "setenta", "oitenta", "noventa", "cem", "cento", "duzentos", "trezentos", "quatrocentos", "quinhentos", "seiscentos",
        "setecentos", "oitocentos", "novecentos", "mil",
    ];
    let bare = |t: &str| t.trim_end_matches(|c: char| !(c.is_alphanumeric() || c == '\'')).len();
    let mut out: Vec<String> = Vec::new();
    for tok in s.split_whitespace() {
        let opens = out.last().is_none_or(|w| w.trim_end_matches(CLOSING).ends_with(SENTENCE_END));
        let tok = destutter_token(tok, opens);
        let word = norm_word(&tok);
        let number = word.contains(|c: char| c.is_ascii_digit()) || DIGITS.contains(&word.as_str());
        // "Fala com ele, ele sabe": over a comma only what cannot end a clause, or has only just
        // opened one, was said twice.
        let first = out.len() < 2 || out[out.len() - 2].ends_with(SIGNS);
        let before = out.len().checked_sub(2).map_or(String::new(), |at| norm_word(&out[at]));
        let repeats = |prev: &String| {
            let letter = !first && prev.starts_with(['A', 'E', 'O']) && bare(prev) == 1; // plan A
            // "Ele para para pensar" says two words, "vou para para a praia" one.
            let stops = word == "para" && lang == Lang::PtBr && !pause::goes_somewhere(&before);
            !word.is_empty() && !number && !stops && norm_word(prev) == word
                // Not over a sign, nor into or out of a quote.
                && match &prev[bare(prev)..] {
                    "" => true,
                    "," => (first || pause::leads_on(&word, lang)) && !letter,
                    _ => false,
                }
                && tok.starts_with(char::is_alphanumeric)
        };
        match out.last_mut().filter(|prev| repeats(prev)) {
            // Keep the first word with what follows the last: "I, I think" → "I think".
            Some(prev) => *prev = format!("{}{}", &prev[..bare(prev)], &tok[bare(&tok)..]),
            None => out.push(tok),
        }
    }
    out.join(" ")
}

// ─────────────────────────────────────────────────────────────────────────────
// Rule 4 — Whitespace normalization (always on)
// ─────────────────────────────────────────────────────────────────────────────

/// Compile-once, apply-once regex replace. WHY `Option` + skip instead of `expect`:
/// `clean()` runs inside the `stop_dictation` command, and ADR-006 forbids a panic
/// crossing the IPC boundary — so a (developer-only) malformed pattern degrades to
/// "skip this normalization stage" rather than panicking. Every `pattern` here is a
/// static literal covered by tests, so the `None` branch is unreachable at runtime; it
/// exists purely to uphold the no-panic rule.
fn re_replace(
    slot: &'static OnceLock<Option<Regex>>,
    pattern: &'static str,
    hay: &str,
    rep: &str,
) -> String {
    match slot.get_or_init(|| Regex::new(pattern).ok()) {
        Some(re) => re.replace_all(hay, rep).into_owned(),
        None => hay.to_string(),
    }
}

fn normalize_whitespace(s: &str) -> String {
    static SPACE_BEFORE: OnceLock<Option<Regex>> = OnceLock::new();
    static AFTER_OPEN: OnceLock<Option<Regex>> = OnceLock::new();
    static MULTISPACE: OnceLock<Option<Regex>> = OnceLock::new();
    static MULTINL: OnceLock<Option<Regex>> = OnceLock::new();

    let s = s.replace('\t', " ");
    // No space before terminators / closing brackets.
    let s = re_replace(&SPACE_BEFORE, r" +([.,;:?!…)\]])", &s, "$1");
    // No space right after an opening bracket.
    let s = re_replace(&AFTER_OPEN, r"([(\[]) +", &s, "$1");
    // Collapse runs of spaces.
    let s = re_replace(&MULTISPACE, r"  +", &s, " ");
    // Trim each line (kills space-before-newline and leading line space).
    let s = s.split('\n').map(str::trim).collect::<Vec<_>>().join("\n");
    // Collapse 3+ newlines to a paragraph break.
    let s = re_replace(&MULTINL, r"\n{3,}", &s, "\n\n");
    s.trim().to_string()
}

// ─────────────────────────────────────────────────────────────────────────────
// Rules 5-6 — Capitalization
// ─────────────────────────────────────────────────────────────────────────────

/// Capitalize the first letter of the text, of a line and of a sentence. A sign inside a
/// word ends nothing ("3.5 kilos", "example.com"), and neither do the period of "p.m." and
/// an ellipsis, so what follows them keeps the case it came with.
fn fix_capitalization(s: &str, lang: Lang) -> String {
    let mut out = String::with_capacity(s.len());
    let mut opens = true; // no letter or digit of the sentence yet
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if opens && c.is_alphabetic() {
            if c.is_lowercase() && chars.peek().is_some_and(|n| n.is_uppercase()) {
                out.push(c);
            } else {
                out.extend(c.to_uppercase());
            }
            opens = false;
            continue;
        }
        if c.is_whitespace() {
            opens |= c == '\n' || ends_a_sentence(&out);
        } else if c.is_numeric() {
            opens = false; // "3 people paid" has its first word already
        }
        out.push(c);
    }
    if lang == Lang::En {
        out = capitalize_pronoun_i(&out);
    }
    out
}

/// Is the last word of `text` the end of a sentence?
fn ends_a_sentence(text: &str) -> bool {
    // With the ones made of single letters ("p.m.", "U.S."). Whisper writes the capital
    // itself where a sentence does start after one.
    const ABBREVIATIONS: &[&str] = &[
        "dr", "dra", "sr", "sra", "mr", "mrs", "ms", "jr", "st", "vs", "inc", "ltd", "approx",
        "ph.d", "av", "cia", "aprox", "pág", "ex",
    ];
    let word = text.rsplit(char::is_whitespace).next().unwrap_or_default();
    let word = word.strip_suffix(')').filter(|w| w.ends_with('.')).unwrap_or(word); // "(So it is.)"
    let bare = without_sign(word).trim_start_matches(|c: char| !c.is_alphabetic()); // "(e.g."
    let abbreviation = word.ends_with('.')
        && (is_abbreviation(bare) || ABBREVIATIONS.contains(&bare.to_lowercase().as_str()));
    word.ends_with(['.', '?', '!']) && !word.ends_with("..") && !abbreviation
}

/// Standalone English `i` (incl. contractions `i'm`, `i'll`) → `I`. En only.
fn capitalize_pronoun_i(s: &str) -> String {
    static I_WORD: OnceLock<Option<Regex>> = OnceLock::new();
    // With a neighbour it is part of something else: "i.e.", "i.imgur.com".
    let glued = |side: &mut dyn Iterator<Item = char>| {
        side.next().is_some_and(|c| ".-/@_".contains(c)) && side.next().is_some_and(char::is_alphanumeric)
    };
    let Some(word) = I_WORD.get_or_init(|| Regex::new(r"\bi\b").ok()) else {
        return s.to_string();
    };
    word.replace_all(s, |found: &regex::Captures| {
        let at = found.get(0).map_or(0..0, |m| m.range());
        let part = glued(&mut s[..at.start].chars().rev()) || glued(&mut s[at.end..].chars());
        if part { "i" } else { "I" }
    })
    .into_owned()
}

// ─────────────────────────────────────────────────────────────────────────────
// Rule 7 — Light number normalization (non-rewriting)
// ─────────────────────────────────────────────────────────────────────────────

fn normalize_numbers(s: &str, lang: Lang) -> String {
    static PT_DEC: OnceLock<Option<Regex>> = OnceLock::new();
    match lang {
        // The space before the sign is the proof that it was dictated (see `is_decimal`).
        // Without it, "10, 11 e 12" would become a decimal: "3 , 14" → "3,14"
        Lang::PtBr => re_replace(&PT_DEC, r"(\d) +, *(\d)", s, "$1,$2"),
        // An English decimal is said with "point", and a period between numbers ends a sentence.
        Lang::En | Lang::Other => s.to_string(),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Rule 8 — Trailing period
// ─────────────────────────────────────────────────────────────────────────────

fn ensure_trailing_period(s: &str) -> String {
    let t = s.trim_end();
    if t.is_empty() {
        return s.to_string();
    }
    let last = t.chars().last().unwrap();
    if matches!(last, '.' | '?' | '!' | '…' | ')' | ']' | '}' | '"' | '\'') {
        return s.to_string();
    }
    format!("{t}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without the mark that a dictated comma carries to the next stage.
    fn substitute_spoken_punctuation(s: &str, lang: Lang) -> String {
        super::substitute_spoken_punctuation(s, lang).replace(DICTATED, "")
    }

    fn opts() -> CleanupOptions {
        CleanupOptions::default()
    }

    // ── Rule 1: spoken punctuation ──────────────────────────────────────────
    #[test]
    fn pt_basic_punctuation() {
        assert_eq!(substitute_spoken_punctuation("olá mundo ponto", Lang::PtBr), "olá mundo.");
        assert_eq!(substitute_spoken_punctuation("um vírgula dois", Lang::PtBr), "um, dois");
    }

    #[test]
    fn pt_longest_phrase_wins() {
        // "ponto e vírgula" must beat "ponto"
        assert_eq!(substitute_spoken_punctuation("x ponto e vírgula y", Lang::PtBr), "x; y");
        // "novo parágrafo" must beat "nova linha"
        assert_eq!(
            substitute_spoken_punctuation("x novo parágrafo y", Lang::PtBr),
            "x\n\ny"
        );
        assert_eq!(substitute_spoken_punctuation("x nova linha y", Lang::PtBr), "x\ny");
    }

    #[test]
    fn pt_parentheses_spacing() {
        assert_eq!(
            substitute_spoken_punctuation("diga abre parênteses isso fecha parênteses", Lang::PtBr),
            "diga (isso)"
        );
    }

    #[test]
    fn en_basic_punctuation() {
        assert_eq!(substitute_spoken_punctuation("hello world period", Lang::En), "hello world.");
        assert_eq!(substitute_spoken_punctuation("yes question mark", Lang::En), "yes?");
        assert_eq!(substitute_spoken_punctuation("one comma two", Lang::En), "one, two");
    }

    #[test]
    fn whole_token_only_never_substring() {
        // "comma" must not fire inside "command"
        assert_eq!(substitute_spoken_punctuation("run the command now", Lang::En), "run the command now");
        // "ponto" must not fire inside "apontamento"
        assert_eq!(substitute_spoken_punctuation("fiz um apontamento", Lang::PtBr), "fiz um apontamento");
    }

    fn assert_clean(lang: Lang, cases: &[(&str, &str)]) {
        for (heard, typed) in cases {
            assert_eq!(clean(heard, lang, &opts()), *typed, "heard: {heard}");
        }
    }

    /// For the sentences that hold no dictated sign and no filler.
    fn assert_untouched(lang: Lang, sentences: &[&str]) {
        for text in sentences {
            assert_eq!(clean(text, lang, &opts()), *text);
        }
    }

    // Regression: Whisper adds its own signs around the dictated ones, and "mark." or
    // "ponto." was never matched. The left side is what whisper-server v1.8.4 wrote for
    // spoken test sentences, or the same shape with other words.
    #[test]
    fn dictated_signs_replace_the_ones_whisper_adds() {
        assert_clean(Lang::En, &[
            ("Can we move the meeting to 3 o'clock tomorrow? Question mark.", "Can we move the meeting to 3 o'clock tomorrow?"),
            ("The report is ready, new paragraph, I will send it today, period.", "The report is ready\n\nI will send it today."),
            ("Congratulations! New paragraph. See you soon.", "Congratulations!\n\nSee you soon."),
            ("It is ready new line I will send it today.", "It is ready\nI will send it today."),
            ("Buy the following colon rice, beans, milk.", "Buy the following: rice, beans, milk."),
            // The sentence that the landing page draws.
            ("um can we move the the meeting uh to three question mark", "Can we move the meeting to three?"),
            // "Do", "no" and "that" are articles or the like only in the other language.
            ("What should I do question mark", "What should I do?"),
            ("Did he say no question mark.", "Did he say no?"),
            ("I like this comma but not that comma sorry", "I like this, but not that, sorry"),
            ("What is next question mark", "What is next?"),
        ]);
        assert_clean(Lang::PtBr, &[
            ("Vamos mudar para as 3 horas, amanhã de manhã, ponto de interrogação.", "Vamos mudar para as 3 horas, amanhã de manhã?"),
            ("O relatório está pronto. Nova linha. Eu mando hoje, ponto.", "O relatório está pronto.\nEu mando hoje."),
            ("Você vê amanhã.de interrogação.", "Você vê amanhã?"),
            ("parabéns.de exclamação novo parágrafo até logo.", "Parabéns!\n\nAté logo."),
            ("Ponto.", "."),
        ]);
    }

    #[test]
    fn a_sign_before_another_dictated_sign_counts() {
        assert_clean(Lang::En, &[("I will send it today period new paragraph thanks", "I will send it today.\n\nThanks")]);
        assert_clean(Lang::PtBr, &[
            ("Eu mando hoje ponto nova linha um abraço", "Eu mando hoje.\nUm abraço"),
            ("Ele disse dois pontos abre aspas bom dia fecha aspas", "Ele disse: \"bom dia\""),
        ]);
        // A sign that cannot follow it proves that it is a word.
        assert_clean(Lang::En, &[("How long is the trial period question mark", "How long is the trial period?")]);
    }

    #[test]
    fn quotes_and_brackets_close_with_one_sign() {
        assert_clean(Lang::PtBr, &[
            ("Ele disse, abre aspas, bom dia, fecha aspas, e saiu.", "Ele disse, \"bom dia\", e saiu."),
            ("Ele disse. Abre aspas. Bom dia. Fecha aspas.", "Ele disse. \"Bom dia.\""),
        ]);
        assert_clean(Lang::En, &[
            ("He asked, open quote, are you there? Close quote.", "He asked, \"are you there?\""),
            ("He said, open quote, I am done, period, close quote.", "He said, \"I am done.\""),
            ("He is the open quote best close quote player.", "He is the \"best\" player."),
            ("It needs an open parenthesis here.", "It needs an open parenthesis here."),
            ("It needs an open paren and a close paren.", "It needs an open paren and a close paren."),
            ("I saw Bob, open parenthesis, my boss, close parenthesis, at the store.", "I saw Bob (my boss) at the store."),
            ("I saw Bob, open parenthesis, my boss, close parenthesis.", "I saw Bob (my boss)."),
        ]);
    }

    #[test]
    fn an_abbreviation_keeps_its_period() {
        for (heard, typed) in [
            ("bread, etc., comma, and water", "bread, etc., and water"),
            ("at 3 p.m. question mark", "at 3 p.m.?"),
            ("at 3 p.m., period.", "at 3 p.m."),
            ("bread, milk, etc. comma and eggs", "bread, milk, etc., and eggs"),
            ("bread, milk, etc… comma and eggs", "bread, milk, etc, and eggs"), // it panicked
            ("bread, milk, etc… Question mark.", "bread, milk, etc?"),
            ("is it on example.com. Question mark.", "is it on example.com?"),
        ] {
            assert_eq!(substitute_spoken_punctuation(heard, Lang::En), typed);
        }
    }

    // Regression: "O ponto de ônibus" became "O. De ônibus".
    #[test]
    fn ordinary_words_are_not_signs() {
        assert_untouched(Lang::PtBr, &[
            "O ponto de ônibus fica perto do mercado.",
            "Chegamos a um ponto importante da reunião.",
            "Eu concordo com você nesse ponto.",
            "A reunião começa às 3 em ponto.",
            "O time fez dois pontos no jogo.",
            "A nova linha de produtos chega em março.",
            "Nossa nova linha chega em março.",
            "A marca lançou sua nova linha.",
            "Lançamos nova linha de crédito.",
            "Ficou um ponto de interrogação sobre o projeto.",
            "Tira as reticências do título.",
            "Os valores são separados por vírgula.",
            "Separe os campos com ponto e vírgula.",
            "Guarda-chuva se escreve com hífen.",
            "Fica um enorme ponto de interrogação sobre o projeto.",
            "Tira a segunda vírgula da frase.",
            "Preste atenção. Vírgula não separa sujeito de verbo.",
        ]);
        assert_untouched(Lang::En, &[
            "The trial period ends in March.",
            "It was a difficult period.",
            "I was waiting for the second period of the game.",
            "A new line of products arrives in March.",
            "We launched our new line of shoes today.",
            "We are launching our new line.",
            "There is a question mark over the whole project.",
            "He made a dash for the door.",
            "He was diagnosed with colon cancer.",
            "Colon cancer is common.",
            "You forgot one comma.",
            "The values are separated by comma, not by semicolon.",
            "The budget is still a big question mark.",
            "The price is the only real question mark at this point.",
            "Could you close quote number 45 in the system?",
            "There's a missing semicolon on line 42.",
            "The Oxford comma matters.",
            "Apple's new line looks amazing.",
            "We are launching a brand new line this summer.",
            "Please add two new line items to the invoice.",
            "She needs colon surgery.",
            "I went to the doctor. Colon problems run in my family.",
        ]);
    }

    #[test]
    fn other_lang_leaves_punctuation_words() {
        assert_eq!(substitute_spoken_punctuation("hola mundo period", Lang::Other), "hola mundo period");
    }

    // ── Rule 2: filler removal ──────────────────────────────────────────────
    #[test]
    fn en_unambiguous_fillers_removed() {
        let r = remove_fillers("um so uh the thing", Lang::En, &opts());
        assert_eq!(r, "so the thing");
    }

    #[test]
    fn en_discourse_like_removed_when_comma_delimited() {
        let r = remove_fillers("it's, like, broken", Lang::En, &opts());
        assert_eq!(r, "it's broken");
    }

    #[test]
    fn en_verb_like_is_kept() {
        assert_eq!(remove_fillers("I like coffee", Lang::En, &opts()), "I like coffee");
        assert_eq!(remove_fillers("it works like this", Lang::En, &opts()), "it works like this");
    }

    #[test]
    fn pt_verb_e_is_kept_filler_e_removed() {
        assert_eq!(remove_fillers("ela é médica", Lang::PtBr, &opts()), "ela é médica");
        assert_eq!(remove_fillers("é, eu acho que sim", Lang::PtBr, &opts()), "eu acho que sim");
    }

    #[test]
    fn multiword_filler_you_know() {
        assert_eq!(remove_fillers("well, you know, it works", Lang::En, &opts()), "well, it works");
        // not a filler when not comma-delimited
        assert_eq!(remove_fillers("do you know him", Lang::En, &opts()), "do you know him");
    }

    #[test]
    fn extra_and_keep_fillers() {
        let mut o = opts();
        o.extra_fillers = vec!["foo".into()];
        assert_eq!(remove_fillers("foo bar foo baz", Lang::En, &o), "bar baz");

        let mut o2 = opts();
        o2.keep_fillers = vec!["like".into()];
        assert_eq!(remove_fillers("it's, like, broken", Lang::En, &o2), "it's, like, broken");
    }

    #[test]
    fn phrase_matches_at_is_whole_token_and_bounds_checked() {
        let tokens = vec!["you", "know", "it"];
        assert!(phrase_matches_at(&tokens, 0, &["you", "know"], str::to_lowercase));
        // Past the end: no panic, no match.
        assert!(!phrase_matches_at(&tokens, 2, &["it", "is"], str::to_lowercase));
        // norm_word strips trailing punctuation before comparing.
        let punct = vec!["like,", "broken"];
        assert!(phrase_matches_at(&punct, 0, &["like"], norm_word));
        assert!(!phrase_matches_at(&punct, 0, &["like"], str::to_lowercase)); // "like," != "like"
    }

    #[test]
    fn should_remove_honors_guard_kind() {
        let ask = |kind, tokens: &[&str], i: usize| {
            let kept: Vec<String> = tokens[..i].iter().map(|t| t.to_string()).collect();
            should_remove(kind, tokens, i + 1, &kept)
        };
        use GuardKind::*;
        // Always: whatever stands around it.
        assert!(ask(Always, &["the", "um", "report"], 1));
        // Between commas: every kind. One comma is not enough.
        for kind in [Aside, AsideOrOpening, AsideOrTag, Opening] {
            assert!(ask(kind, &["a,", "x,", "b"], 1), "{kind:?}");
            assert!(!ask(kind, &["a", "x,", "b"], 1), "{kind:?}");
            assert!(!ask(kind, &["a,", "x", "b"], 1), "{kind:?}");
        }
        // At the start of a sentence, before a comma and more than a short answer.
        for (kind, removed) in [(Aside, false), (AsideOrOpening, true), (AsideOrTag, false), (Opening, true)] {
            assert_eq!(ask(kind, &["x,", "b", "c", "d"], 0), removed, "{kind:?}");
            assert_eq!(ask(kind, &["a.", "x,", "b", "c", "d"], 1), removed, "{kind:?}");
            assert!(!ask(kind, &["x,", "b", "c."], 0), "{kind:?}");
            assert!(!ask(kind, &["x,", "b.", "c", "d"], 0), "{kind:?}");
        }
        assert!(ask(Opening, &["x", "b"], 0)); // the comma is optional
        assert!(!ask(Opening, &["x?"], 0)); // it is all there is to say
        // At the end of a sentence, unless it asks something.
        assert!(ask(AsideOrTag, &["a,", "x."], 1));
        assert!(ask(AsideOrTag, &["a,", "x"], 1));
        assert!(!ask(AsideOrTag, &["a,", "x?"], 1));
        assert!(!ask(AsideOrOpening, &["a,", "x."], 1));
    }

    // Regression: one comma anywhere near was enough, so sentences lost their verb.
    #[test]
    fn a_word_of_the_sentence_is_not_a_filler() {
        assert_untouched(Lang::PtBr, &[
            "Meu irmão, que mora em Lisboa, é médico.",
            "Por exemplo, é importante chegar cedo.",
            "O João, que trabalha aqui, sabe a resposta.",
            "Ele não sabe, mas eu sei.",
            "Desde então, tudo mudou.",
            "Mesmo assim, eu fui.",
            "A resposta é, na verdade, não.",
            "Você vem amanhã, né?",
            "Isso, pra mim, é, sem dúvida, o melhor caminho.",
            "É, na verdade, um problema de configuração.",
            "É, concordo.",
            "Quem me conhece, sabe.",
            "Preciso saber a marca, tipo, ano e modelo.",
            "Nome, tipo, tamanho e preço de cada peça.",
        ]);
        assert_untouched(Lang::En, &[
            "Some people, like my brother, never sleep.",
            "My kids, Ana and John, like pizza.",
            "The thing is, you know the answer.",
            "As you know, the deadline is Friday.",
            "What is it like, really?",
            "He was taken to the ER.",
            "If you know, you know.",
            "You know, don't you?",
            "Actually, no.",
            "I'm done, you know?",
            "People do business with people they know, like, and trust.",
            "Like, comment, and subscribe to the channel.",
        ]);
    }

    // Regression: the sign glued to a filler went away with it.
    #[test]
    fn a_removed_filler_hands_its_sign_over() {
        assert_clean(Lang::En, &[
            ("The report is ready, uh, period.", "The report is ready."),
            ("Can you send it, um, question mark.", "Can you send it?"),
            ("We could go, uh", "We could go"),
            ("I think, um... we can go.", "I think, we can go."),
            ("Yes. Um. Okay.", "Yes. Okay."),
        ]);
        assert_clean(Lang::PtBr, &[
            ("Ela é médica, né.", "Ela é médica."),
            ("Ah, é, né.", "É."),
            ("O carro, tipo, quebrou ontem.", "O carro, quebrou ontem."),
            ("Você vem amanhã, né, ponto de interrogação.", "Você vem amanhã, né?"),
        ]);
    }

    // Regression: behind a hesitation the noun was taken for a sign, and the word was lost.
    #[test]
    fn a_hesitation_does_not_turn_a_noun_into_a_sign() {
        assert_clean(Lang::En, &[
            ("I missed my, um, period.", "I missed my period."),
            ("I missed my, you know, um, period.", "I missed my period."),
            ("He had surgery on his, um, colon.", "He had surgery on his, colon."),
            ("The car came to a, um, full stop.", "The car came to a full stop."),
            ("We're launching our, um, new line.", "We're launching our new line."),
            ("How long is the trial, um, period?", "How long is the trial, period?"),
            ("It's a, um, big question mark.", "It's a big question mark."),
            ("There's a, um, question mark over it.", "There's a question mark over it."),
            ("The report is ready, um, period.", "The report is ready."),
        ]);
        assert_clean(Lang::PtBr, &[
            ("Esse é o, hum, ponto.", "Esse é o ponto."),
            ("Qual é o, eh, ponto?", "Qual é o ponto?"),
            ("Entendi o seu, hum, ponto, mas discordo.", "Entendi o seu, ponto, mas discordo."),
            ("Lançamos a nossa, hum, nova linha.", "Lançamos a nossa, nova linha."),
            ("Está pronto, hum, ponto.", "Está pronto."),
        ]);
    }

    // Regression: a verb behind a hesitation, or at the end of its clause, was taken for a filler.
    #[test]
    fn a_verb_that_looks_like_a_filler_stays() {
        assert_clean(Lang::En, &[
            ("If you see something you, um, like, let me know.", "If you see something you, like, let me know."),
            ("It was, um, like, really good.", "It was really good."),
        ]);
        assert_clean(Lang::PtBr, &[
            ("Só a Ana, que trabalha lá, sabe, mas tá de férias.", "Só a Ana, que trabalha lá, sabe, mas tá de férias."),
            ("É difícil, sabe, mas vale a pena.", "É difícil, mas vale a pena."),
        ]);
    }

    // Regression: "he's, um, not here" kept a comma that belonged to the "um".
    #[test]
    fn the_commas_of_a_filler_go_with_it() {
        assert_clean(Lang::En, &[
            ("He's, um, not exactly the best driver.", "He's not exactly the best driver."),
            ("Can you, um, send me the, uh, slides?", "Can you send me the slides?"),
            ("We need eggs, milk, bread, and, like, some fruit.", "We need eggs, milk, bread, and some fruit."),
            ("Can we move the meeting, uh, to 3 o'clock?", "Can we move the meeting to 3 o'clock?"),
            ("The report is, um, late, and it's, like, so long.", "The report is late, and it's so long."),
            ("I need you to, you know, be there.", "I need you to be there."),
            ("What kind of, uh, budget do we have?", "What kind of budget do we have?"),
            ("I, um, think it's fine.", "I think it's fine."),
            ("I don't, uh, know.", "I don't know."),
        ]);
        assert_clean(Lang::PtBr, &[
            ("Eu, é, não sei o que dizer.", "Eu não sei o que dizer."),
            ("O problema é, sabe, que ninguém avisou.", "O problema é que ninguém avisou."),
            ("A minha, hum, irmã quer um, ah, café.", "A minha irmã quer um café."),
            ("Vamos mudar a reunião, hum, para as 3.", "Vamos mudar a reunião para as 3."),
            ("A gente vai para, hum, a praia.", "A gente vai para a praia."),
            ("O nome dele é, ah, Carlos.", "O nome dele é Carlos."),
            ("Eles são, tipo, melhores amigos.", "Eles são melhores amigos."),
            ("Acho que a gente, hum, vai amanhã.", "Acho que a gente vai amanhã."),
        ]);
    }

    /// Run a filler through the `|` of each sentence: its comma has to stay.
    fn assert_comma_stays(lang: Lang, filler: &str, sentences: &[&str]) {
        for sentence in sentences {
            let said = sentence.replace('|', &format!(", {filler},"));
            assert_clean(lang, &[(&said, &sentence.replace('|', ","))]);
        }
    }

    // Each of these reads as something else, or as two sentences in one, without its comma.
    #[test]
    fn en_a_comma_of_the_sentence_outlives_the_filler() {
        assert_comma_stays(Lang::En, "um", &[
            "I don't know| it's complicated.",
            "That's how it is| and we like it.",
            "I know what the problem is| the server is down.",
            "Yes, it is| the report is ready.",
            "I think she is| John told me yesterday.",
            "My brother is| my sister isn't.",
            "No| to the left.",
            "She's| to be honest, not ready.",
            "He's| between you and me, lazy.",
            "Could you| John, help me?",
            "My wife and I| we decided to move.",
            "So do I| the food is great there.",
            "Where is she| at work?",
            "You don't have to| John will do it.",
            "I didn't want to| my mom made me.",
            "If you want to| call me.",
            "She's easy to talk to| my sister loves her.",
            "The guy I work with| the tall one, called.",
            "He didn't come| to my surprise.",
            "We need plan A| plan B is too expensive.",
            "From the left| from the right.",
            "It's at my mom's| can you pick it up?",
            "I can't| ask John.",
            "It isn't| try again tomorrow.",
            "And you| how have you been?",
            "And you| are you coming?",
            "I| forget it.",
            "The code is| hold on a second, 4512.",
            "The printer is| is it broken again?",
            "We'd love to| send us the address.",
            "Oh my| look at the time.",
            "Move it| to Monday I can't.",
        ]);
    }

    #[test]
    fn pt_a_comma_of_the_sentence_outlives_the_filler() {
        assert_comma_stays(Lang::PtBr, "hum", &[
            "Não| para de brincar.",
            "O carro para| a moto não.",
            "Meu pai era| minha mãe não.",
            "O João foi| a Maria ficou.",
            "Falta uma| procura no armário.",
            "Preciso de um| dois bastam.",
            "É meu| me devolve.",
            "Ele falou não sei o que| eu nem ouvi direito.",
            "Ele já sabe| que bom.",
            "Ela gosta das mesmas coisas que eu| acho isso ótimo.",
            "Eu| meu irmão e minha mãe vamos viajar.",
            "Você| Maria, pode vir aqui um minuto?",
            "Eu| sinceramente, não gostei.",
            "De manhã| de tarde e de noite.",
            "Gosto do João| da Maria e do Pedro.",
            "É muito caro| pra mim não compensa.",
            "Eu passo no banco| de lá eu te ligo.",
            "Pode ser na segunda ou| não, na terça.",
            "Fica na| espera, é na Rua Augusta.",
            "A reunião é| amanhã eu te falo.",
            "Ela é| tenho certeza.",
            "Ela não falou| que eu me lembre.",
            "Beleza, falou| que eu tô atrasado.",
            "Meu pai era| que Deus o tenha, um homem bom.",
            "Você| é claro.",
            "Ela| acho que foi ela.",
            "O preço não mudou| para 2027 vai mudar.",
            "Ele| ao contrário de mim, gosta de acordar cedo.",
        ]);
        assert_comma_stays(Lang::PtBr, "né", &[
            "É| vamos ver.",
            "Pois é| a vida é assim.",
            "A culpa foi minha| eu esqueci de avisar.",
            "A Maria| que trabalha comigo, vai ajudar.",
        ]);
    }

    #[test]
    fn a_dictated_comma_is_no_pause() {
        assert_clean(Lang::En, &[
            ("I sent it to comma um the boss.", "I sent it to, the boss."),
            ("It is fine um comma but slow.", "It is fine, but slow."),
            ("He's, comma, um, not here.", "He's, not here."),
            ("Yes comma yes I agree.", "Yes, yes I agree."),
            ("Let me think, um, ellipsis, the red one.", "Let me think… the red one."),
        ]);
        assert_clean(Lang::PtBr, &[("Eu quero um, ah, vírgula, café.", "Eu quero um, café.")]);
    }

    // Regression: the capital was on the filler, and went away with it.
    #[test]
    fn a_removed_filler_hands_its_capital_over() {
        assert_clean(Lang::En, &[
            ("I work until 5 p.m. Um, can you call me then?", "I work until 5 p.m. Can you call me then?"),
            ("Wait... Actually, it works fine now.", "Wait... It works fine now."),
            ("It's done. Um, iPhone prices went up.", "It's done. iPhone prices went up."),
            ("He said \"no.\" Um, then he left.", "He said \"no.\" Then he left."),
            ("We left at 3 p.m. Th-the car broke down.", "We left at 3 p.m. The car broke down."),
        ]);
        assert_clean(Lang::PtBr, &[("Eu não sei... Então vamos embora.", "Eu não sei... Vamos embora.")]);
    }

    // ── Rule 3: repeat collapse ─────────────────────────────────────────────
    #[test]
    fn adjacent_duplicates_collapse() {
        assert_eq!(collapse_repeats("the the cat", Lang::En), "the cat");
        assert_eq!(collapse_repeats("eu eu fui", Lang::PtBr), "eu fui");
    }

    // Regression: digits, signs and quotes went away with a word that was said twice.
    #[test]
    fn only_a_stutter_collapses() {
        for text in [
            "The code is 5, 5, 3, 1.",
            "My number is 555 555 1234.",
            "Dial five five five.",
            "The answer is no; no one called.",
            "Please re-read the no-nonsense document.",
            "She drew an S-shaped curve after a t-test.",
            "The deal is fifty fifty.",
            "I told him, him and no one else.",
            "Whatever you do, do not open the door.",
            "If she says no, no problem.",
            "D-Day was in June.",
            "He is an ex-executive.",
        ] {
            assert_clean(Lang::En, &[(text, text)]);
        }
        for text in ["Fala com ele, ele sabe.", "Se der errado o plano A, a gente viaja.", "Quem pode, pode.", "Ele nunca para para pensar."] {
            assert_clean(Lang::PtBr, &[(text, text)]);
        }
        assert_clean(Lang::En, &[
            ("He said, \"No, no, no.\"", "He said, \"No.\""),
            ("I'll send the, the report.", "I'll send the report."),
        ]);
        assert_clean(Lang::PtBr, &[
            ("Vou para para a praia.", "Vou para a praia."),
            ("Uns duzentos, duzentos e cinquenta reais.", "Uns duzentos, duzentos e cinquenta reais."),
            ("We tried it (twice twice) today.", "We tried it (twice) today."),
        ]);
    }

    // Regression: the comma of the pause was left in the middle of the sentence.
    #[test]
    fn a_repeat_keeps_the_last_sign() {
        assert_clean(Lang::En, &[
            ("I, um, I think we should go.", "I think we should go."),
            ("The, the report is ready.", "The report is ready."),
        ]);
        assert_clean(Lang::PtBr, &[("Eu, hum, eu acho que sim.", "Eu acho que sim."), ("Tchau, tchau!", "Tchau!")]);
    }

    #[test]
    fn broken_word_stutter_collapses() {
        assert_eq!(collapse_repeats("th-the cat", Lang::En), "the cat");
        assert_eq!(collapse_repeats("wh-what is it", Lang::En), "what is it");
    }

    #[test]
    fn destutter_token_only_collapses_a_true_prefix_stutter() {
        // Positive: left is a strict alphabetic prefix of the right → collapse.
        assert_eq!(destutter_token("th-the", false), "the");
        // Negative guards: a real hyphenated compound must survive untouched.
        assert_eq!(destutter_token("I-it", true), "It");
        assert_eq!(destutter_token("S-shaped", false), "S-shaped"); // no stutter has a capital there
        assert_eq!(destutter_token("t-test.", false), "t-test.");
        assert_eq!(destutter_token("well-known", false), "well-known"); // left not a prefix of right
        assert_eq!(destutter_token("ab-cd", false), "ab-cd"); // no prefix relation
        assert_eq!(destutter_token("a-b-c", false), "a-b-c"); // a second hyphen disqualifies it
        assert_eq!(destutter_token("the-the", false), "the-the"); // left.len() >= right.len()
    }

    #[test]
    fn non_adjacent_and_cross_sentence_preserved() {
        assert_eq!(collapse_repeats("good. good morning", Lang::En), "good. good morning");
        assert_eq!(collapse_repeats("very good very good", Lang::En), "very good very good");
    }

    // ── Rule 4: whitespace ──────────────────────────────────────────────────
    #[test]
    fn whitespace_normalization() {
        assert_eq!(normalize_whitespace("a   b"), "a b");
        assert_eq!(normalize_whitespace("a ."), "a.");
        assert_eq!(normalize_whitespace("( x )"), "(x)");
        assert_eq!(normalize_whitespace("trailing   "), "trailing");
        assert_eq!(normalize_whitespace("a\n\n\n\nb"), "a\n\nb");
    }

    // ── Rules 5-6: capitalization ───────────────────────────────────────────
    #[test]
    fn sentence_capitalization() {
        assert_eq!(fix_capitalization("hello. world", Lang::En), "Hello. World");
        assert_eq!(fix_capitalization("olá. mundo", Lang::PtBr), "Olá. Mundo");
    }

    #[test]
    fn capitalization_preserves_interior_and_skips_leading_nonletter() {
        assert_eq!(fix_capitalization("buy iPhone now", Lang::En), "Buy iPhone now");
        assert_eq!(fix_capitalization("(hello)", Lang::En), "(Hello)");
    }

    // Regression: any period made the next letter a capital ("3.5 Kilos", "example.Com").
    #[test]
    fn only_the_end_of_a_sentence_leads_to_a_capital() {
        for text in [
            "The bag weighs 3.5 kilos.",
            "Write to me at example.com or call.",
            "We left at 3 p.m. and got home at 5.",
            "Bring bread, milk, etc. and some water.",
            "Wait... there is more… and more.",
            "\"Are you there?\" she asked.",
            "3 people paid.",
            "One option (e.g. the red one), i.e. this one.",
            "She has a Ph.D. in physics and lives on Main St. in Boston.",
            "iPhone prices went up. eBay is down.",
            "Go to https://i.example.com/a.png today.",
        ] {
            assert_eq!(fix_capitalization(text, Lang::En), text);
        }
        assert_eq!(fix_capitalization("vai? vou! ok.\nsim", Lang::PtBr), "Vai? Vou! Ok.\nSim");
        assert_eq!(fix_capitalization("com 10% de desconto. 3 dias. fim", Lang::PtBr), "Com 10% de desconto. 3 dias. Fim");
    }

    #[test]
    fn en_pronoun_i() {
        assert_eq!(fix_capitalization("then i think i'm late", Lang::En), "Then I think I'm late");
    }

    #[test]
    fn pronoun_i_only_for_english() {
        // pt/Other must not touch a lone "i"
        assert_eq!(fix_capitalization("vou ali i depois", Lang::PtBr), "Vou ali i depois");
    }

    // ── Rule 7: numbers ─────────────────────────────────────────────────────
    #[test]
    fn light_number_spacing() {
        assert_eq!(normalize_numbers("3 , 14", Lang::PtBr), "3,14");
        // Whisper's own signs separate numbers, they do not make one.
        assert_eq!(normalize_numbers("dias 10, 11 e 12", Lang::PtBr), "dias 10, 11 e 12");
        assert_eq!(normalize_numbers("in 2019. 3 years later", Lang::En), "in 2019. 3 years later");
        assert_eq!(clean("Pesa 3 vírgula 14 quilos.", Lang::PtBr, &opts()), "Pesa 3,14 quilos.");
        assert_clean(Lang::PtBr, &[
            ("Comprei 3 vírgula mas quero 4.", "Comprei 3, mas quero 4."),
            ("Dia 10, vírgula, 15 horas, ponto.", "Dia 10, 15 horas."),
        ]);
        assert_clean(Lang::En, &[("The total is 45, period. 3 people paid.", "The total is 45. 3 people paid.")]);
        // never converts number words
        assert_eq!(normalize_numbers("twenty three", Lang::En), "twenty three");
    }

    // ── Rule 8: trailing period ─────────────────────────────────────────────
    #[test]
    fn trailing_period() {
        assert_eq!(ensure_trailing_period("hello"), "hello.");
        assert_eq!(ensure_trailing_period("hello."), "hello.");
        assert_eq!(ensure_trailing_period("really?"), "really?");
        assert_eq!(ensure_trailing_period(""), "");
    }

    // ── Rule 9 + clean() end-to-end ─────────────────────────────────────────
    #[test]
    fn clean_empty_and_all_filler() {
        assert_eq!(clean("   ", Lang::En, &opts()), "");
        assert_eq!(clean("um uh er", Lang::En, &opts()), "");
    }

    #[test]
    fn clean_is_deterministic() {
        let input = "um so, like, the the thing is broken period";
        let a = clean(input, Lang::En, &opts());
        let b = clean(input, Lang::En, &opts());
        assert_eq!(a, b);
    }

    #[test]
    fn clean_end_to_end_en() {
        let out = clean("um so the the report is done period", Lang::En, &opts());
        assert_eq!(out, "So the report is done.");
    }

    #[test]
    fn clean_end_to_end_pt() {
        let out = clean("então eu fiz o relatório ponto", Lang::PtBr, &opts());
        assert_eq!(out, "Eu fiz o relatório.");
    }

    #[test]
    fn clean_is_idempotent_on_clean_text() {
        for heard in ["the report is done.", "It is done, new paragraph, I will send it today, period."] {
            let once = clean(heard, Lang::En, &opts());
            assert_eq!(clean(&once, Lang::En, &opts()), once);
        }
    }

    #[test]
    fn clean_all_toggles_off_keeps_text() {
        let o = CleanupOptions {
            remove_fillers: false,
            spoken_punctuation: false,
            collapse_repeats: false,
            fix_capitalization: false,
            normalize_numbers: false,
            ensure_trailing_period: false,
            extra_fillers: vec![],
            keep_fillers: vec![],
        };
        // Only whitespace normalization (Rule 4, always on) applies.
        assert_eq!(clean("um  the   thing", Lang::En, &o), "um the thing");
    }

    // ── Data tables + glue ──────────────────────────────────────────────────
    #[test]
    fn data_tables_present() {
        assert!(!filler_set(Lang::PtBr).is_empty());
        assert!(!filler_set(Lang::En).is_empty());
        assert!(filler_set(Lang::Other).is_empty());
        assert!(!punctuation_map(Lang::PtBr).is_empty());
        assert!(!punctuation_map(Lang::En).is_empty());
        assert!(punctuation_map(Lang::Other).is_empty());
    }

    #[test]
    fn lang_from_code_maps() {
        assert_eq!(lang_from_code("pt"), Lang::PtBr);
        assert_eq!(lang_from_code("pt-BR"), Lang::PtBr);
        assert_eq!(lang_from_code("en"), Lang::En);
        assert_eq!(lang_from_code("EN-US"), Lang::En);
        assert_eq!(lang_from_code("fr"), Lang::Other);
        // Names, as whisper-server writes them in its reply.
        assert_eq!(lang_from_code("portuguese"), Lang::PtBr);
        assert_eq!(lang_from_code("english"), Lang::En);
        assert_eq!(lang_from_code("spanish"), Lang::Other);
    }
}
