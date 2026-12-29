//! Whisper writes the pauses around a filler as commas: "he's, um, not here". When the
//! filler goes, this decides whether the comma before it goes too.
//!
//! A comma too many is a blemish, but one too few can change what was said ("Não, hum, para
//! com isso" is not "Não para com isso"). So it goes only after words that do not end a clause
//! ("the", "he's", "and"), or where the next word shows that this one did not, and any doubt
//! keeps it.

use super::{without_sign, Lang, SENTENCE_END, SIGNS};

/// The place a filler was removed from.
pub(super) struct Pause<'a> {
    /// The words of the clause before the filler, from its opening, in lower case.
    clause: Vec<String>,
    /// Does it open the sentence? "Yes, it is, um, ..." is an answer.
    first: bool,
    /// The last of them as it was written.
    last: &'a str,
    /// What follows the filler.
    rest: &'a [&'a str],
    /// "Né" and "sabe" close a clause. A hesitation can stand anywhere.
    tag: bool,
}

fn plain(token: &str) -> String {
    without_sign(token).to_lowercase().replace('’', "'")
}

fn has(list: &[&str], word: &str) -> bool {
    list.contains(&word)
}

const EN_DETERMINER: &[&str] = &["a", "an", "the", "my", "your", "our", "their", "every"];
const PT_ARTICLE: &[&str] = &["o", "a", "os", "as"];
const PT_DETERMINER: &[&str] = &[
    "o", "a", "os", "as", "um", "uma", "meu", "minha", "meus", "minhas", "seu", "sua", "seus",
    "suas", "nosso", "nossa", "esse", "essa", "este", "esta", "aquele", "aquela", "só", "cada",
];

/// Can the word not end a clause? Also what makes "the, the report" a stutter and "I told
/// him, him and no one else" not.
pub(super) fn leads_on(word: &str) -> bool {
    has(EN_DETERMINER, word)
        || has(PT_ARTICLE, word)
        || has(&["and", "or", "but", "if"], word)
        || has(PT_LEADS, word)
}

const SAYS: &[&str] = &[
    "acho", "acha", "achei", "disse", "falou", "falei", "espero", "parece", "sabe", "sabia", "sei",
];
const PT_LEADS: &[&str] = &[
    "e", "ou", "mas", "se", "de", "do", "da", "dos", "das", "em", "no", "na", "nos", "nas", "num",
    "numa", "ao", "aos", "por", "pelo", "pela", "pelos", "pelas", "com", "pra", "pro", "pros", "pras",
];

impl<'a> Pause<'a> {
    /// `before` is the text so far, `rest` the text after the filler. `None` when either is
    /// missing: then there is no comma between two words.
    pub(super) fn new(before: &'a [String], rest: &'a [&'a str], filler: &str) -> Option<Self> {
        let (last, earlier) = before.split_last().filter(|(last, _)| last.ends_with(','))?;
        rest.first()?;
        let opening = earlier.iter().rposition(|w| w.ends_with(SIGNS)).map_or(0, |at| at + 1);
        let clause = before[opening..].iter().map(|w| plain(w)).collect();
        let first = opening == 0 || earlier[opening - 1].ends_with(SENTENCE_END);
        let tag = has(&["né", "sabe"], filler);
        Some(Pause { clause, first, last: without_sign(last), rest, tag })
    }

    /// Does the sentence run on from one side of the pause to the other?
    pub(super) fn runs_on(&self, lang: Lang) -> bool {
        // "Plan A, um, plan B": a letter, not the article.
        let letter = self.clause.len() > 1 && has(&["A", "E", "O"], self.last);
        if letter || self.starts_over() || self.leads_to_aside() {
            return false;
        }
        match lang {
            Lang::En => self.runs_on_en(),
            Lang::PtBr => self.runs_on_pt(),
            Lang::Other => false,
        }
    }

    /// The word `back` places before the filler in its clause, or "".
    fn word(&self, back: usize) -> &str {
        self.clause.len().checked_sub(back).map_or("", |at| self.clause[at].as_str())
    }

    fn next(&self, ahead: usize) -> String {
        self.rest.get(ahead).map(|t| plain(t)).unwrap_or_default()
    }

    fn mentions(&self, list: &[&str]) -> bool {
        self.clause.iter().any(|w| has(list, w))
    }

    /// "Can you, um, can you", or a list: "de manhã, hum, de tarde".
    fn starts_over(&self) -> bool {
        let next = self.next(0);
        !has(PT_ARTICLE, &next) && (2..=4).any(|back| self.word(back) == next)
    }

    /// "He's, um, in my opinion, right": the comma opens what the next one closes.
    fn leads_to_aside(&self) -> bool {
        const OPENS: &[&str] = &[
            "to", "of", "at", "from", "with", "as", "in", "if", "for", "by", "on", "between", "like",
            "after", "before", "without", "under", "how", "what", "what's", "believe", "however",
            "according", "since", "though", "whatever", "despite", "para", "pra", "de", "do", "da",
            "em", "no", "na", "como", "se", "por", "segundo", "conforme", "sem", "com", "apesar",
            "até", "depois", "antes", "quando", "pelo", "pela", "entre",
        ];
        const GOES_ON: &[&str] = &[
            "and", "but", "or", "so", "because", "which", "e", "mas", "ou", "porque", "então", "um",
            "uh", "er", "erm", "hmm", "like", "you", "hum", "ah", "eh", "né", "tipo", "sabe", "é",
        ];
        let within = if has(OPENS, &self.next(0)) {
            14
        } else if has(EN_DETERMINER, self.word(1)) || has(PT_LEADS, self.word(1)) {
            return false; // "the, um, report, which I sent"
        } else {
            2
        };
        let ends = self.rest.iter().position(|t| t.ends_with(SIGNS));
        ends.is_some_and(|at| {
            at < within && self.rest[at].ends_with(',') && !has(GOES_ON, &self.next(at + 1))
        })
    }

    fn runs_on_en(&self) -> bool {
        const PRONOUN: &[&str] = &["i", "you", "he", "she", "it", "we", "they"];
        const LEADS: &[&str] = &["that", "there", "here", "what", "who", "let"];
        const ASKS: &[&str] =
            &["can", "could", "will", "would", "do", "does", "did", "should", "are", "is", "have"];
        const WONDERS: &[&str] = &["what", "where", "when", "how", "why", "who"];
        const AMOUNT: &[&str] = &["kind", "sort", "type", "lot", "lots", "couple", "bunch"];
        const MOVES: &[&str] = &["move", "moved", "push", "pushed", "change", "changed", "reschedule"];

        let (last, next, len) = (self.word(1), self.next(0), self.clause.len());
        if has(&["and", "or", "but", "if"], last) {
            return true;
        }
        let asks = has(PRONOUN, last)
            && ((len == 2 && has(ASKS, self.word(2)))
                || (len == 3 && has(&ASKS[..8], self.word(2)) && has(WONDERS, self.word(3))));
        if asks && next == "please" {
            return true;
        }
        if self.starts_clause_en() {
            return false;
        }
        let contraction = last.split_once('\'').is_some_and(|(subject, verb)| {
            (has(PRONOUN, subject) || has(LEADS, subject)) && has(&["s", "re", "ve", "ll", "m", "d"], verb)
        });
        let subject = has(PRONOUN, last)
            && (len == 1 || (len == 2 && has(&["and", "but", "if", "when", "because"], self.word(2))));
        has(EN_DETERMINER, last)
            || contraction
            || ((subject || asks) && !self.stands_apart_en())
            || (last == "of" && has(AMOUNT, self.word(2)))
            || self.leads_to_verb_en()
            || self.is_said_of_en()
            // "Move the meeting, um, to 3 o'clock"
            || (next == "to" && self.mentions(MOVES) && is_time(&self.next(1)))
    }

    /// "I have to, um, go" and "I don't, um, know", not "I don't have to, um, John will" or "if
    /// you want to, um, call me".
    fn leads_to_verb_en(&self) -> bool {
        const VERBS: &[&str] = &[
            "be", "go", "do", "get", "make", "have", "see", "say", "take", "tell", "send", "ask",
            "check", "know", "find", "talk", "buy", "work", "try", "help", "use", "look", "start",
            "finish", "change", "move", "write", "read", "meet", "think", "leave", "give", "add",
            "remember", "want", "need", "understand", "believe",
        ];
        let last = self.word(1);
        let denies = last.ends_with("n't") && self.clause.len() == 2;
        let free = |w: &String| {
            !w.ends_with("n't") && !has(&["not", "never", "if", "when", "what", "as", "where", "how"], w)
        };
        // "I need you to, um, send me", but "I'd love to, um, send me the date".
        let order = self.next(1) == "me" && !has(&["you", "him", "her", "them"], self.word(2));
        has(VERBS, &self.next(0)) && !order && (denies || (last == "to" && self.clause.iter().all(free)))
    }

    /// "The report is, um, late". After "it is" the sentence may be over ("I think it is").
    fn is_said_of_en(&self) -> bool {
        const BENDS: &[&str] = &[
            "what", "where", "who", "how", "which", "why", "when", "that", "if", "as", "than", "here",
            "there", "one", "i", "you", "he", "she", "it", "we", "they",
        ];
        const SUBJECT: &[&str] = &["the", "my", "your", "our", "their", "this", "these", "those"];
        let len = self.clause.len();
        let noun = (3..7).contains(&len) && has(SUBJECT, self.word(len)) && !self.mentions(BENDS);
        let pronoun = len == 2 && self.first && has(&BENDS[14..], self.word(2));
        has(&["is", "are", "was", "were"], self.word(1)) && (noun || pronoun)
            && !self.stands_apart_en()
            && !self.next(0).ends_with("n't") // "it is, um, isn't it?"
    }

    /// Does what follows name something new? "I, um, the others and Ana", "is she, um, at work?"
    fn stands_apart_en(&self) -> bool {
        const APART: &[&str] = &[
            "his", "her", "some", "one", "nobody", "everybody", "everyone", "someone", "me", "him",
            "them", "us", "at", "in", "on", "to", "of", "for", "from", "with", "by", "good", "fine",
        ];
        let next = self.next(0);
        has(EN_DETERMINER, &next)
            || has(APART, &next)
            || is_number(&next)
            || self.rest[0].starts_with(char::is_uppercase)
    }

    /// Does what follows start a sentence of its own? "It's, um, we should go".
    fn starts_clause_en(&self) -> bool {
        const SUBJECT: &[&str] =
            &["i", "you", "he", "she", "we", "they", "it", "that", "this", "there", "let"];
        const OPENING: &[&str] = &[
            "and", "but", "because", "maybe", "please", "thanks", "thank", "sorry", "don't", "then",
            "can", "could", "no", "yes", "never", "wait",
        ];
        const VERB: &[&str] = &["is", "are", "was", "were", "has", "have", "can", "will", "said", "told"];
        let subject = |ahead: usize| {
            let word = self.next(ahead);
            has(SUBJECT, word.split('\'').next().unwrap_or_default())
        };
        let next = self.next(0);
        // "It's, um, the server is down": not "it's the server".
        let own_verb = self.word(1).contains('\'') && self.stands_apart_en() && {
            let end = self.rest.iter().position(|t| t.ends_with(SIGNS)).unwrap_or(self.rest.len());
            (1..=end).any(|at| has(VERB, &self.next(at)) || self.next(at).ends_with("n't"))
        };
        // "It's, like, so good" goes on, "it's, um, so we left" does not.
        let none = next == "no" && self.word(1) == "there's";
        subject(0) || (has(OPENING, &next) && !none) || (next == "so" && subject(1)) || own_verb
    }

    fn runs_on_pt(&self) -> bool {
        const MOVES: &[&str] = &[
            "mudar", "muda", "mudou", "mudei", "marcar", "marca", "marcou", "marcamos", "passar",
            "passa", "passou", "adiar", "adiou", "remarcar", "remarcou", "adiantar",
        ];
        let (last, next, len) = (self.word(1), self.next(0), self.clause.len());
        if has(&["e", "ou", "mas", "se"], last) || (last == "que" && self.que_goes_on()) {
            return true;
        }
        // "O problema é, sabe, que ninguém avisou", not "ele é, hum, que pena".
        if next == "que" && self.rest.len() > 2 && (self.is_said_of_pt() || self.says_that()) {
            return true;
        }
        if self.starts_clause_pt() {
            return false;
        }
        if has(PT_ARTICLE, last) || has(PT_LEADS, last) {
            return true;
        }
        if self.tag {
            return false;
        }
        let new_thing = has(PT_DETERMINER, &next) || is_number(&next) || self.names();
        // "Um, hum, café." ends there, "falta uma, hum, procura no armário" does not.
        let one_word = has(&["um", "uma"], last) && self.rest[0].ends_with(SENTENCE_END);
        // "A minha, hum, irmã", but "esse é o meu, hum, cadê o seu".
        let owned = has(&["meu", "minha", "meus", "minhas", "seu", "sua", "nosso", "nossa"], last)
            && len == 2
            && has(PT_ARTICLE, self.word(2));
        let hour = if has(&["as", "às"], &self.next(1)) { 2 } else { 1 };
        (!new_thing && (one_word || owned || self.is_subject_pt() || (next != "que" && self.is_said_of_pt())))
            || (self.names() && self.mentions(&["nome"]) && self.is_said_of_pt())
            || (last == "para" && self.is_preposition())
            // "Mudar a reunião, hum, para as 3"
            || (has(&["para", "pra"], &next) && self.mentions(MOVES) && is_time(&self.next(hour)))
    }

    /// "Disse que, hum, vai", not "não sei o que" or "sei lá por que".
    fn que_goes_on(&self) -> bool {
        !has(&["o", "a", "por", "pra", "para", "do", "no", "de", "com", "em", "sem"], self.word(2))
    }

    /// "Você sabe, hum, que eu não gosto", not "ele já sabe, hum, que bom" or "que eu saiba".
    fn says_that(&self) -> bool {
        const WHO: &[&str] = &["eu", "você", "ele", "ela", "eles", "elas", "o", "a", "os", "as", "não"];
        has(SAYS, self.word(1)) && has(WHO, &self.next(1)) && self.next(2) != "saiba"
    }

    /// "Vai para, hum, a praia". "Para" is a verb too: "o carro para, hum, a moto não".
    fn is_preposition(&self) -> bool {
        const GOES: &[&str] = &[
            "vai", "vou", "vamos", "vão", "ir", "indo", "fui", "fomos", "foram", "voltar", "volta",
            "voltou", "viajar", "mandar", "manda", "mandei", "levar", "leva", "levei", "ligar", "ligou",
            "mudar", "mudou", "olha", "olhar",
        ];
        has(GOES, self.word(2))
    }

    /// "Eu, hum, não sei" and "acho que a gente, hum, vai", not "mais velho que eu".
    fn is_subject_pt(&self) -> bool {
        const APART: &[&str] =
            &["de", "do", "da", "em", "no", "na", "com", "para", "pra", "que", "também", "mesmo"];
        let (last, len) = (self.word(1), self.clause.len());
        let words = match last {
            "eu" | "você" | "vocês" | "ele" | "ela" | "eles" | "elas" | "nós" => 1,
            "gente" if self.word(2) == "a" => 2,
            _ => return false,
        };
        let joined = match self.word(words + 1) {
            "" => true,
            "que" => has(SAYS, self.word(words + 2)),
            "e" => len == words + 1,
            joint => has(&["mas", "se", "quando", "porque"], joint),
        };
        joined && self.rest.len() > 1 && !has(APART, &self.next(0))
    }

    /// "O carro é, hum, caro". Without a subject like that the sentence may be over: "pois é".
    fn is_said_of_pt(&self) -> bool {
        const BENDS: &[&str] = &[
            "como", "que", "quem", "quanto", "quantos", "onde", "quando", "qual", "não", "já", "se",
            "também", "eu", "você", "ele", "ela", "assim", "aqui", "lá", "ali",
        ];
        const SUBJECT: &[&str] = &["o", "a", "os", "as", "meu", "minha", "seu", "sua", "nosso", "nossa"];
        let len = self.clause.len();
        let noun = (3..7).contains(&len) && has(SUBJECT, self.word(len)) && !self.mentions(BENDS);
        let pronoun = len == 2 && self.first && has(&["ele", "ela", "eles", "elas"], self.word(2));
        has(&["é", "são", "era", "eram"], self.word(1)) && (noun || pronoun)
    }

    fn starts_clause_pt(&self) -> bool {
        const OPENING: &[&str] = &[
            "eu", "você", "vocês", "ele", "ela", "eles", "elas", "nós", "e", "mas", "então", "porque",
            "não", "ninguém", "vamos", "cadê", "obrigado", "obrigada", "desculpa", "esquece", "relaxa",
            "olha", "sim", "tanto", "deixa",
        ];
        const SUBJECT: &[&str] = &["eu", "você", "vocês", "ele", "ela", "eles", "elas", "nós", "gente"];
        let next = self.next(0);
        // After "eu", "não" goes on; after a verb it is a new start.
        let goes_on = next == "não" && has(SUBJECT, self.word(1));
        (has(OPENING, &next) && !goes_on) || (next == "a" && self.next(1) == "gente")
    }

    /// Is the next word a name, or another word with a capital?
    fn names(&self) -> bool {
        self.rest[0].starts_with(char::is_uppercase)
    }
}

fn is_number(word: &str) -> bool {
    const COUNT: &[&str] = &["dois", "duas", "três", "quatro", "cinco", "dez", "two", "three", "ten"];
    word.starts_with(|c: char| c.is_ascii_digit()) || has(COUNT, word)
}

fn is_time(word: &str) -> bool {
    const DAYS: &[&str] = &[
        "tomorrow", "today", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday",
        "sunday", "amanhã", "hoje", "segunda", "terça", "quarta", "quinta", "sexta", "sábado", "domingo",
    ];
    has(DAYS, word) || is_number(word)
}
