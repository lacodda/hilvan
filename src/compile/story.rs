//! The mini-story: its shape, the schema the writer is held to, and the
//! check a reply has to pass before the learner sees it.
//!
//! The check reads the story the way the reader reads a text - the same
//! sentences, the same lexicon, the same arithmetic of what a word is held
//! as ([`hilvan_core::cover`]) - so a story that passes is a text whose
//! every word is in hand but the new ones, and the reader will say so when
//! it opens it.

use std::collections::{BTreeMap, HashMap};
use std::ops::RangeInclusive;

use hilvan_core::cover::{self, Hold, Standing};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::slice::Slice;
use crate::import::{self, Format};
use crate::lexicon;
use crate::pack::word_id;
use crate::reading;

/// How many new words a story brings: Hoge's three, enough to be worth a
/// story and few enough to be heard in it again and again.
pub const NEW_WORDS: usize = 3;

/// How often each new word is said in the story, at least.
pub const TIMES: usize = 2;

/// How long a story is, in sentences.
pub const SENTENCES: RangeInclusive<usize> = 10..=18;

/// How many questions follow it.
pub const QUESTIONS: RangeInclusive<usize> = 6..=10;

/// The longest title, in characters.
const TITLE_CHARS: usize = 80;

/// How many strays a refusal names: enough to fix a reply by, short enough
/// to read.
const NAMED: usize = 30;

/// A mini-story, as the writer returns it and the learner reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Story {
    pub title: String,
    /// One string a paragraph.
    pub paragraphs: Vec<String>,
    pub new_words: Vec<NewWord>,
    pub questions: Vec<Question>,
    /// The ids of the formulas it is built on.
    pub formulas: Vec<String>,
}

/// A word the story brings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewWord {
    /// As the candidates write it.
    pub word: String,
    /// What it means in the story, in the learner's own language.
    pub meaning: String,
}

/// A question about the story, and the answer it gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub question: String,
    pub answer: String,
}

/// The JSON Schema a writer's reply is held to: what the API is asked to
/// keep to, and what the desk passes to Claude Code.
#[must_use]
pub fn schema() -> Value {
    let string = json!({ "type": "string" });
    json!({
        "type": "object",
        "properties": {
            "title": string,
            "paragraphs": { "type": "array", "items": string },
            "new_words": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": { "word": string, "meaning": string },
                    "required": ["word", "meaning"],
                    "additionalProperties": false
                }
            },
            "questions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": { "question": string, "answer": string },
                    "required": ["question", "answer"],
                    "additionalProperties": false
                }
            },
            "formulas": { "type": "array", "items": string }
        },
        "required": ["title", "paragraphs", "new_words", "questions", "formulas"],
        "additionalProperties": false
    })
}

impl Story {
    /// The story as one text: its paragraphs, a blank line between them.
    #[must_use]
    pub fn body(&self) -> String {
        self.paragraphs.iter().map(|paragraph| paragraph.trim()).collect::<Vec<_>>().join("\n\n")
    }

    /// The story as the reader keeps it: its paragraphs, then each question
    /// with its answer as a paragraph of its own - Hoge's order, the story
    /// told and then asked about.
    #[must_use]
    pub fn text(&self) -> String {
        let mut paragraphs: Vec<String> = self.paragraphs.iter().map(|paragraph| paragraph.trim().to_string()).collect();
        paragraphs.extend(
            self.questions
                .iter()
                .map(|question| format!("{} {}", question.question.trim(), question.answer.trim())),
        );
        paragraphs.join("\n\n")
    }

    /// Its paragraphs as the reader cuts them into sentences.
    #[must_use]
    pub fn sentences(&self, language: &str) -> Vec<Vec<String>> {
        paragraphs(&self.body(), language)
    }

    /// The word ids of its new words.
    #[must_use]
    pub fn new_ids(&self, language: &str) -> Vec<String> {
        self.new_words.iter().map(|new| word_id(language, &new.word)).collect()
    }
}

/// A text's paragraphs as the reader cuts them into sentences.
fn paragraphs(text: &str, language: &str) -> Vec<Vec<String>> {
    let document = import::written(Format::Plain, text, lexicon::of(language));
    document.chapters.into_iter().flat_map(|chapter| chapter.paragraphs).collect()
}

/// Checks a reply against the slice it was written from: its shape, its
/// length, and that every word in it is in hand, a name, or one of exactly
/// [`NEW_WORDS`] candidates said at least [`TIMES`] times.
///
/// # Errors
///
/// Every reason the reply is refused, in words the writer can fix it by.
pub fn check(slice: &Slice, reply: &Value) -> Result<Story, Vec<String>> {
    let mut story: Story = serde_json::from_value(reply.clone()).map_err(|error| vec![format!("the reply is not the material asked for: {error}")])?;
    let mut reasons = Vec::new();
    let candidates: HashMap<String, &str> = slice
        .candidates
        .iter()
        .map(|candidate| (candidate.lemma.to_lowercase(), candidate.lemma.as_str()))
        .collect();
    new_words(slice, &candidates, &mut story, &mut reasons);
    let paragraphs = shape(slice, &mut story, &mut reasons);
    words(slice, &candidates, &story, &paragraphs, &mut reasons);
    if reasons.is_empty() { Ok(story) } else { Err(reasons) }
}

/// The new words: as many as asked, each a candidate - written then as the
/// candidates write it - each once, each with a meaning.
fn new_words(slice: &Slice, candidates: &HashMap<String, &str>, story: &mut Story, reasons: &mut Vec<String>) {
    let mut seen = Vec::new();
    for new in &mut story.new_words {
        let key = new.word.trim().to_lowercase();
        match candidates.get(&key) {
            Some(lemma) => new.word = (*lemma).to_string(),
            None => reasons.push(format!(
                "\"{}\" is not one of the candidates; the new words come from that list",
                new.word.trim()
            )),
        }
        if seen.contains(&key) {
            reasons.push(format!("\"{}\" is given twice as a new word", new.word));
        }
        seen.push(key);
        new.meaning = new.meaning.trim().to_string();
        if new.meaning.is_empty() {
            reasons.push(format!("\"{}\" has no meaning in {}", new.word, slice.native.name));
        }
    }
    if story.new_words.len() != NEW_WORDS {
        reasons.push(format!(
            "the story brings {} new words; it has to bring exactly {NEW_WORDS}",
            story.new_words.len()
        ));
    }
}

/// The story's shape: a title, its length in sentences, the questions, the
/// formulas it names. Gives its paragraphs as the reader cuts them.
fn shape(slice: &Slice, story: &mut Story, reasons: &mut Vec<String>) -> Vec<Vec<String>> {
    story.title = story.title.trim().to_string();
    if story.title.is_empty() || story.title.chars().count() > TITLE_CHARS {
        reasons.push(format!("the title has to be there and at most {TITLE_CHARS} characters long"));
    }
    let paragraphs = story.sentences(&slice.target.code);
    let count = paragraphs.iter().map(Vec::len).sum::<usize>();
    if !SENTENCES.contains(&count) {
        reasons.push(format!(
            "the story has {count} sentences; it has to have {} to {}",
            SENTENCES.start(),
            SENTENCES.end()
        ));
    }
    if !QUESTIONS.contains(&story.questions.len()) {
        reasons.push(format!(
            "there are {} questions; there have to be {} to {}",
            story.questions.len(),
            QUESTIONS.start(),
            QUESTIONS.end()
        ));
    }
    for formula in &story.formulas {
        if !slice.formulas.iter().any(|begun| &begun.id == formula) {
            reasons.push(format!("\"{formula}\" is not the id of a shape the learner has begun"));
        }
    }
    paragraphs
}

/// Every running word, read as the reader reads it - the story's sentences
/// first, then the title, the questions and the answers: in hand, a name,
/// or a new word, and each new word said at least [`TIMES`] times in the
/// story.
fn words(slice: &Slice, candidates: &HashMap<String, &str>, story: &Story, paragraphs: &[Vec<String>], reasons: &mut Vec<String>) {
    let language = slice.target.code.as_str();
    let told = paragraphs.iter().map(Vec::len).sum::<usize>();
    // Read exactly as the reader will read the text it becomes - a word is
    // a name there only if the text shows it to be one - and the title,
    // which the reader shows as a heading, apart from it.
    let text: Vec<String> = self::paragraphs(&story.text(), language).into_iter().flatten().collect();
    let text: Vec<&str> = text.iter().map(String::as_str).collect();
    let title = [story.title.as_str()];
    let known = slice.known_ids();
    let new_ids = story.new_ids(language);

    let mut strays: BTreeMap<String, usize> = BTreeMap::new();
    let mut said = vec![0usize; new_ids.len()];
    for (lines, story_lines) in [(&text[..], told), (&title[..], 0)] {
        let analysis = reading::analyse(language, lines);
        let holds: Vec<Option<Hold>> = analysis
            .lemmas
            .iter()
            .map(|id| {
                if new_ids.contains(id) {
                    Some(Hold::Deck)
                } else {
                    known.contains(id).then_some(Hold::Sewn)
                }
            })
            .collect();
        let new_index = which(&analysis.lemmas, &new_ids);
        for (line, tokens) in analysis.tokens.iter().enumerate() {
            for token in tokens {
                match cover::standing(&token.piece, &holds) {
                    Standing::Unknown | Standing::Beyond => {
                        let spelling: String = lines[line]
                            .chars()
                            .skip(token.start as usize)
                            .take(token.length as usize)
                            .collect::<String>()
                            .to_lowercase();
                        *strays.entry(spelling).or_default() += 1;
                    }
                    Standing::Deck if line < story_lines => {
                        let mut counted = Vec::new();
                        for lemma in token.piece.parts.iter().flatten() {
                            if let Some(&new) = new_index.get(lemma)
                                && !counted.contains(&new)
                            {
                                said[new] += 1;
                                counted.push(new);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if !strays.is_empty() {
        let mut named: Vec<(String, usize)> = strays.into_iter().collect();
        named.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let total = named.len();
        let list: Vec<String> = named.iter().take(NAMED).map(|(word, times)| format!("{word} ({times})")).collect();
        let more = if total > NAMED {
            format!(" and {} more", total - NAMED)
        } else {
            String::new()
        };
        reasons.push(format!(
            "these words are neither the learner's nor the new ones: {}{more}. Say those things with the words on the list",
            list.join(", ")
        ));
    }
    for (new, times) in story.new_words.iter().zip(&said) {
        if *times < TIMES && candidates.contains_key(&new.word.to_lowercase()) {
            reasons.push(format!("\"{}\" is said {times} times in the story; say it at least {TIMES} times", new.word));
        }
    }
}

/// Which new word each lemma of an analysis is, by its index.
fn which(lemmas: &[String], new_ids: &[String]) -> HashMap<u32, usize> {
    lemmas
        .iter()
        .enumerate()
        .filter_map(|(index, id)| Some((u32::try_from(index).ok()?, new_ids.iter().position(|new| new == id)?)))
        .collect()
}

/// Where the new words stand in a sentence: the character each starts at,
/// how long it is, and which of the story's new words it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Mark {
    pub start: u32,
    pub length: u32,
    pub word: usize,
}

/// A sentence of a story, with its new words marked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    pub text: String,
    pub marks: Vec<Mark>,
}

/// The story's paragraphs as sentences, the new words marked: what the
/// learner reads before deciding.
#[must_use]
pub fn marked(story: &Story, language: &str) -> Vec<Vec<Line>> {
    let paragraphs = story.sentences(language);
    let lines: Vec<&str> = paragraphs.iter().flatten().map(String::as_str).collect();
    let analysis = reading::analyse(language, &lines);
    let new_ids = story.new_ids(language);
    let which = which(&analysis.lemmas, &new_ids);
    let mut tokens = analysis.tokens.into_iter();
    paragraphs
        .into_iter()
        .map(|sentences| {
            sentences
                .into_iter()
                .map(|text| {
                    let marks = tokens
                        .next()
                        .unwrap_or_default()
                        .into_iter()
                        .filter_map(|token| {
                            let word = token.piece.parts.iter().flatten().find_map(|lemma| which.get(lemma).copied())?;
                            Some(Mark {
                                start: token.start,
                                length: token.length,
                                word,
                            })
                        })
                        .collect();
                    Line { text, marks }
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::compile::slice::{Candidate, Formula, Language};

    /// A learner who holds the words of the story below but "key", "lost"
    /// and "door", which are candidates.
    fn slice() -> Slice {
        let known = "a an the and but so then he she it they his her is am are was were be have has had do does did not no yes \
                     go come see look find want can cannot home house in on at to of with every day morning night where what who \
                     tom anna open happy sad very now again at last too there here this that one"
            .split_whitespace()
            .map(str::to_string)
            .collect();
        Slice {
            as_of: Utc::now(),
            native: Language {
                code: "ru".into(),
                name: "Russian".into(),
            },
            target: Language {
                code: "en".into(),
                name: "English".into(),
            },
            known,
            formulas: vec![Formula {
                id: "be".into(),
                name: "to be".into(),
                pattern: "<pronoun> + am/is/are".into(),
                example: Some("I am at home.".into()),
            }],
            candidates: ["key", "lose", "door", "window"]
                .into_iter()
                .map(|lemma| Candidate {
                    lemma: lemma.into(),
                    gloss: None,
                    waiting: false,
                })
                .collect(),
            recent: Vec::new(),
        }
    }

    fn story() -> Value {
        json!({
            "title": "Tom and the key",
            "paragraphs": [
                "Tom has a key. It is a very happy key. Every morning Tom goes to the door.",
                "One day Tom cannot find the key. He lost it! He is sad. He looks in the house.",
                "Anna comes. She has the key. It was on the door. Tom lost the key, but Anna found it. Tom opens the door. He is happy again."
            ],
            "new_words": [
                { "word": "key", "meaning": "ключ" },
                { "word": "Lose", "meaning": "терять" },
                { "word": "door", "meaning": "дверь" }
            ],
            "questions": [
                { "question": "Does Tom have a key?", "answer": "Yes, he does." },
                { "question": "Is the key happy?", "answer": "Yes, it is." },
                { "question": "Where does Tom go every morning?", "answer": "To the door." },
                { "question": "Can Tom find the key?", "answer": "No, he cannot." },
                { "question": "Who has the key?", "answer": "Anna has the key." },
                { "question": "Is Tom happy at last?", "answer": "Yes, he is." }
            ],
            "formulas": ["be"]
        })
    }

    #[test]
    fn a_story_in_the_learners_words_passes_and_is_written_as_the_candidates_write_it() {
        let story = check(&slice(), &story()).unwrap_or_else(|reasons| panic!("refused: {reasons:?}"));
        assert_eq!(story.new_words[1].word, "lose");
        assert_eq!(story.sentences("en").iter().map(Vec::len).sum::<usize>(), 13);
    }

    #[test]
    fn a_word_outside_the_list_is_refused_by_name() {
        let mut reply = story();
        reply["paragraphs"][0] = json!("Tom has a key. Suddenly it is a very happy key. Every morning Tom goes to the door.");
        let reasons = check(&slice(), &reply).unwrap_err();
        assert!(reasons.iter().any(|reason| reason.contains("suddenly (1)")), "{reasons:?}");
    }

    #[test]
    fn a_name_is_a_name_only_where_the_reader_will_see_it_as_one() {
        // "Violet" is a rare word of the lexicon: a name only where it
        // stands capitalised inside a sentence of the text. Opening its
        // sentences in the story and mid-title, it is a stray: the reader
        // shows the title as a heading, and would underline it in the text.
        let mut reply = story();
        reply["paragraphs"][2] = json!("Violet comes. She has the key. It was on the door. Tom lost the key, but Anna found it. Tom opens the door.");
        reply["title"] = json!("Tom and Violet");
        let reasons = check(&slice(), &reply).unwrap_err();
        assert!(reasons.iter().any(|reason| reason.contains("violet (1)")), "{reasons:?}");

        // Asked about inside a question, it is a name in the text the
        // reader keeps - the questions are part of it - and passes.
        reply["title"] = json!("Tom and the key");
        reply["questions"][1] = json!({ "question": "Is Violet happy?", "answer": "Yes, she is." });
        check(&slice(), &reply).unwrap_or_else(|reasons| panic!("refused: {reasons:?}"));
        let story: Story = serde_json::from_value(reply).unwrap();
        assert!(story.text().ends_with("Is Tom happy at last? Yes, he is."), "the questions follow the story");
    }

    #[test]
    fn a_stray_in_a_question_or_an_answer_is_refused_too() {
        let mut reply = story();
        reply["questions"][0]["answer"] = json!("Certainly, he does.");
        let reasons = check(&slice(), &reply).unwrap_err();
        assert!(reasons.iter().any(|reason| reason.contains("certainly")), "{reasons:?}");
    }

    #[test]
    fn a_new_word_has_to_be_a_candidate_and_said_twice() {
        let mut reply = story();
        reply["new_words"][2] = json!({ "word": "window", "meaning": "окно" });
        let reasons = check(&slice(), &reply).unwrap_err();
        // "door" is no longer new, so it strays; "window" is never said.
        assert!(reasons.iter().any(|reason| reason.contains("door (")), "{reasons:?}");
        assert!(reasons.iter().any(|reason| reason.contains("\"window\" is said 0 times")), "{reasons:?}");

        let mut reply = story();
        reply["new_words"][2] = json!({ "word": "chair", "meaning": "стул" });
        let reasons = check(&slice(), &reply).unwrap_err();
        assert!(
            reasons.iter().any(|reason| reason.contains("\"chair\" is not one of the candidates")),
            "{reasons:?}"
        );
    }

    #[test]
    fn three_new_words_exactly() {
        let mut reply = story();
        reply["new_words"].as_array_mut().unwrap().pop();
        let reasons = check(&slice(), &reply).unwrap_err();
        assert!(reasons.iter().any(|reason| reason.contains("exactly 3")), "{reasons:?}");
    }

    #[test]
    fn a_story_too_short_or_with_too_few_questions_is_refused() {
        let mut reply = story();
        reply["paragraphs"] = json!(["Tom has a key. He lost the key. The key was on the door. The door is open."]);
        reply["questions"].as_array_mut().unwrap().truncate(2);
        let reasons = check(&slice(), &reply).unwrap_err();
        assert!(reasons.iter().any(|reason| reason.contains("4 sentences")), "{reasons:?}");
        assert!(reasons.iter().any(|reason| reason.contains("2 questions")), "{reasons:?}");
    }

    #[test]
    fn a_formula_not_begun_is_refused_and_a_reply_of_another_shape_too() {
        let mut reply = story();
        reply["formulas"] = json!(["would-like"]);
        assert!(check(&slice(), &reply).unwrap_err().iter().any(|reason| reason.contains("would-like")));
        assert!(check(&slice(), &json!({ "story": "Once upon a time" })).unwrap_err()[0].contains("not the material"));
    }

    #[test]
    fn the_new_words_are_marked_where_they_stand() {
        let story = check(&slice(), &story()).unwrap();
        let lines = marked(&story, "en");
        let first = &lines[0][0];
        assert_eq!(first.text, "Tom has a key.");
        assert_eq!(first.marks, vec![Mark { start: 10, length: 3, word: 0 }]);
        // "lost" is a form of "lose", the second new word.
        assert!(lines[1].iter().any(|line| line.marks.iter().any(|mark| mark.word == 1)));
    }
}
