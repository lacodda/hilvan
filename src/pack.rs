//! Packs: the material a learner starts from, as data rather than code.
//!
//! A pack is one TOML file of grammar formulas with worked samples and the
//! words to substitute into them - `packs/en-from-ru/pack.toml` teaches
//! English to a Russian speaker. The native language of the learner is a
//! property of the pack (ADR 0002), which is why Russian appears in this
//! product only inside a pack and never as a string in the code.
//!
//! A pack also names the words its sentences teach, with what each means in
//! the learner's own language. A word enters the deck only inside a
//! sentence: the pack marks which words a worked example carries, and the
//! loader checks each mark against the sentence - "went" is a form of "go" -
//! with the lexicon of the language (see [`crate::lexicon`]).
//!
//! And a pack says how its formulas hang together and what counts as right:
//! the parents each formula stands on, always earlier in its sequence, the
//! other answers a typed turn may give ("I'd like" for "I would like"), and
//! the slots that take the learner's own words (ADR 0007).
//!
//! Beside its own words a pack carries a glossary: what every lemma of the
//! language's lexicon means in the learner's language, one line each in a
//! file next to the pack. The reader glosses any word of a text with it
//! (ADR 0012).
//!
//! Loading is idempotent: the same pack loaded twice leaves the database as
//! it was, and a pack whose contents changed replaces its own formulas and
//! words without touching what the learner has learnt about them.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::lexicon;
use crate::progress::Cefr;
use crate::say::{Filling, Template};
use crate::scheduling::{Direction, Kind};

/// A pack as it is written on disk. See `packs/en-from-ru/README.md` for the
/// shape and what each field is for.
#[derive(Debug, Clone, Deserialize)]
pub struct Pack {
    /// Stable id, matching the directory the file lives in.
    pub id: String,
    /// Bumped when the contents change.
    pub version: i64,
    /// The language the prompts are written in.
    pub native: String,
    /// The language being learnt.
    pub target: String,
    /// The formulas, in no particular order: `order` decides the sequence.
    #[serde(default, rename = "formula")]
    pub formulas: Vec<Formula>,
    /// The words the formulas' sentences teach.
    #[serde(default, rename = "word")]
    pub words: Vec<Word>,
    /// What the sentences are about - food, the road, work - in the order a
    /// sitting of one topic offers them.
    #[serde(default, rename = "topic")]
    pub topics: Vec<Topic>,
    /// The file of the glossary, next to the pack's own: `glossary.tsv`.
    #[serde(default)]
    pub glossary: Option<String>,
    /// The glossary as [`Pack::read`] found it: each lemma and what it means,
    /// in the order of the file.
    #[serde(skip)]
    pub glosses: Vec<(String, String)>,
}

/// A word a pack teaches: a lemma of the language being learnt, and what it
/// means in the learner's own.
///
/// How common the word is and how it sounds are not here: they belong to the
/// language, and its lexicon says them.
#[derive(Debug, Clone, Deserialize)]
pub struct Word {
    /// As written: "doctor", "I", "Monday" - or a phrase the deck learns as
    /// one word: a collocation, "make a decision", or a phrasal verb, "turn
    /// off". Each of its words is found in a sentence by its forms, in order,
    /// a few others allowed between them ([`lexicon::locate`]).
    pub lemma: String,
    /// What it means, in the pack's native language.
    pub gloss: String,
}

/// What some of a pack's sentences are about: a sitting can be of one topic.
#[derive(Debug, Clone, Deserialize)]
pub struct Topic {
    /// Stable across versions, as the sentences name it: "food".
    pub id: String,
    /// As the app shows it, in the language of the interface: "Food".
    pub name: String,
}

/// The id a word's card keys on: the language and the lowercase lemma.
#[must_use]
pub fn word_id(language: &str, lemma: &str) -> String {
    format!("{language}:{}", lemma.to_lowercase())
}

/// Reads a glossary file: `#` comments, then `lemma<TAB>gloss` a line.
///
/// # Errors
///
/// Fails on a line that is not two tab-separated fields, with its number.
pub fn read_glossary(text: &str) -> Result<Vec<(String, String)>> {
    let mut glosses = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split('\t');
        let (Some(lemma), Some(gloss), None) = (fields.next(), fields.next(), fields.next()) else {
            bail!("line {} is not `lemma<TAB>gloss`: {line:?}", index + 1);
        };
        glosses.push((lemma.to_string(), gloss.trim().to_string()));
    }
    Ok(glosses)
}

/// Which of the three ways a shape can be said.
///
/// The three are one shape, not three: a learner who can say "I am tired" and
/// cannot ask "Are you tired?" has half a formula. Naming the form lets the
/// drill put the three on one card behind a switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Form {
    Statement,
    Negation,
    Question,
}

impl Form {
    /// The word stored in the formula row.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Statement => "statement",
            Self::Negation => "negation",
            Self::Question => "question",
        }
    }

    /// Reads a form back from a formula row.
    ///
    /// # Errors
    ///
    /// Fails when the word is not one of the three.
    pub fn parse(value: &str) -> Result<Self, UnknownForm> {
        match value {
            "statement" => Ok(Self::Statement),
            "negation" => Ok(Self::Negation),
            "question" => Ok(Self::Question),
            other => Err(UnknownForm(other.to_string())),
        }
    }
}

/// A form that is not one of the three.
#[derive(Debug, thiserror::Error)]
#[error("{0:?} is not a form: expected statement, negation or question")]
pub struct UnknownForm(String);

/// One assembly pattern the learner builds sentences from.
#[derive(Debug, Clone, Deserialize)]
pub struct Formula {
    /// Stable across pack versions: the database keys on it.
    pub id: String,
    /// What the learner sees as the title.
    pub name: String,
    /// The assembly shown compactly, with `<placeholder>` holes.
    pub pattern: String,
    /// The sentence a substitution says, with `<slot>` and `<slot:form>`
    /// holes (see [`crate::say`]). Required when the formula has slots: the
    /// pattern is a scaffold, and a scaffold is not an answer.
    #[serde(default)]
    pub say: Option<String>,
    /// One paragraph in the pack's native language.
    pub explanation: String,
    /// The order formulas are introduced in.
    pub order: i64,
    /// The level of the Common European Framework it belongs to: what the
    /// grammar half of the learner's level is counted from. Absent, the
    /// formula is counted at none.
    #[serde(default)]
    pub level: Option<Cefr>,
    /// The shape this formula is one form of, when it is: `be-present` holds
    /// a statement, a negation and a question. Absent for a formula that has
    /// no sisters - `let's`, `how much` - and the drill shows those without a
    /// switch.
    #[serde(default)]
    pub family: Option<String>,
    /// Which form of the family this is. Required with `family`, meaningless
    /// without it.
    #[serde(default)]
    pub form: Option<Form>,
    /// The formulas this one is built from: "would like" stands on "want
    /// to". A formula opens only once every parent is sewn, and every parent
    /// comes earlier in the pack's sequence, so the tree cannot loop.
    #[serde(default)]
    pub parents: Vec<String>,
    /// Other sentences just as right as `say`, in its syntax: "<pronoun>'d
    /// like <thing>." beside "<pronoun> would like <thing>.". A typed answer
    /// matching any of them is right.
    #[serde(default)]
    pub accept: Vec<String>,
    #[serde(default, rename = "sample")]
    pub samples: Vec<Sample>,
    #[serde(default, rename = "slot")]
    pub slots: Vec<Slot>,
}

/// A worked example: what a correct answer looks like, and the words it
/// teaches.
#[derive(Debug, Clone, Deserialize)]
pub struct Sample {
    pub native: String,
    pub target: String,
    /// Lemmas of `target` the learner meets here, each declared once in the
    /// pack's `[[word]]` list. The words the formula itself is about - the
    /// pronoun, the "am" - are the formula's, and are left out.
    #[serde(default)]
    pub words: Vec<String>,
    /// Other spellings just as right: "I am not hungry." beside "I'm not
    /// hungry.".
    #[serde(default)]
    pub accept: Vec<String>,
    /// The topics the sentence is about, each one the pack declares.
    #[serde(default)]
    pub topics: Vec<String>,
}

/// A hole in the pattern the drill substitutes into.
#[derive(Debug, Clone, Deserialize)]
pub struct Slot {
    /// Matches a `<placeholder>` in the pattern.
    pub name: String,
    /// Which of the learner's own words the slot takes besides its values,
    /// when it takes any. Such a slot asks no form of its value: a word the
    /// learner typed in carries none.
    #[serde(default)]
    pub takes: Option<OwnKind>,
    pub values: Vec<Value>,
}

pub use hilvan_core::material::{OwnKind, UnknownKind};

/// One filling for a slot: the word in both languages, and the forms that
/// agree with it.
///
/// Forms are the keys beside `native` and `target` - `{ native = "он",
/// target = "he", be = "is" }` - because agreement belongs to the word, and a
/// table of pronouns kept somewhere else is a second truth about them.
#[derive(Debug, Clone, Deserialize)]
pub struct Value {
    pub native: String,
    pub target: String,
    #[serde(flatten)]
    pub forms: BTreeMap<String, String>,
}

impl Filling for Value {
    fn word(&self) -> &str {
        &self.target
    }

    fn form(&self, name: &str) -> Option<&str> {
        self.forms.get(name).map(String::as_str)
    }
}

impl Pack {
    /// Reads and validates a pack file.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be read, is not valid TOML, or does not
    /// hold a usable pack - see [`Pack::validate`].
    pub fn read(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).with_context(|| format!("cannot read the pack at {}", path.display()))?;
        let mut pack: Self = toml::from_str(&text).with_context(|| format!("{} is not a valid pack file", path.display()))?;
        if let Some(name) = &pack.glossary {
            let file = path.parent().unwrap_or_else(|| Path::new(".")).join(name);
            let text = std::fs::read_to_string(&file).with_context(|| format!("cannot read the glossary at {}", file.display()))?;
            pack.glosses = read_glossary(&text).with_context(|| format!("{} is not a valid glossary", file.display()))?;
        }
        pack.validate().with_context(|| format!("the pack at {} cannot be loaded", path.display()))?;
        Ok(pack)
    }

    /// Checks the things a pack has to get right before it reaches a learner.
    ///
    /// A broken pack is caught here rather than halfway through a load,
    /// because a half-loaded pack is a drill that skips a formula without
    /// saying so.
    ///
    /// # Errors
    ///
    /// Fails on an empty pack, a duplicate formula id, a formula with no
    /// sample, a slot with no values, a duplicate slot name within a formula,
    /// a slot whose name has no matching `<placeholder>` in the pattern, a
    /// form without a family, two formulas claiming the same form of the
    /// same family, a word that is not where the pack says it is (see
    /// `validate_words`), or a glossary that does not match the lexicon (see
    /// `validate_glossary`).
    pub fn validate(&self) -> Result<()> {
        if self.id.trim().is_empty() {
            bail!("the pack has no id");
        }
        if self.formulas.is_empty() {
            bail!("the pack holds no formulas");
        }

        let mut seen = HashSet::new();
        for formula in &self.formulas {
            if !seen.insert(formula.id.as_str()) {
                bail!("two formulas share the id {:?}", formula.id);
            }
            if formula.samples.is_empty() {
                // Without an example the learner is asked to produce a shape
                // nobody has shown them once.
                bail!("formula {:?} has no sample", formula.id);
            }

            let mut slot_names = HashSet::new();
            for slot in &formula.slots {
                if !slot_names.insert(slot.name.as_str()) {
                    bail!("formula {:?} has two slots called {:?}", formula.id, slot.name);
                }
                if slot.values.is_empty() {
                    bail!("slot {:?} of formula {:?} has no values", slot.name, formula.id);
                }
                // A typed answer names the value it was asked with by what it
                // says; two values saying the same are one value told twice.
                let mut targets = HashSet::new();
                if let Some(value) = slot.values.iter().find(|value| !targets.insert(value.target.as_str())) {
                    bail!("slot {:?} of formula {:?} holds {:?} twice", slot.name, formula.id, value.target);
                }
                // A slot the pattern does not mention cannot be substituted
                // into: the drill would silently ignore it.
                let placeholder = format!("<{}>", slot.name);
                if !formula.pattern.contains(&placeholder) {
                    bail!(
                        "formula {:?} has a slot {:?}, but its pattern {:?} has no {placeholder}",
                        formula.id,
                        slot.name,
                        formula.pattern
                    );
                }
            }
            validate_say(formula)?;
        }

        self.validate_parents()?;
        self.validate_families()?;
        self.validate_words()?;
        self.validate_topics()?;
        self.validate_glossary()
    }

    /// The rules that make a topic a sitting worth starting.
    ///
    /// A topic has an id and a name, once; every topic a sentence names is
    /// declared, once per sentence; every declared topic is in some
    /// sentence, or its sitting would hold nothing; and a sentence two
    /// formulas share is about the same things in both.
    fn validate_topics(&self) -> Result<()> {
        let mut declared = HashSet::new();
        for topic in &self.topics {
            if topic.id.trim().is_empty() || topic.name.trim().is_empty() {
                bail!("a topic has no id or no name");
            }
            if !declared.insert(topic.id.as_str()) {
                bail!("two topics share the id {:?}", topic.id);
            }
        }
        let mut used = HashSet::new();
        let mut sentences: HashMap<&str, BTreeSet<&str>> = HashMap::new();
        for formula in &self.formulas {
            for sample in &formula.samples {
                let mut named = BTreeSet::new();
                for topic in &sample.topics {
                    if !declared.contains(topic.as_str()) {
                        bail!(
                            "formula {:?} puts {:?} in the topic {topic:?}, which the pack does not declare",
                            formula.id,
                            sample.target
                        );
                    }
                    if !named.insert(topic.as_str()) {
                        bail!("formula {:?} puts {:?} in {topic:?} twice", formula.id, sample.target);
                    }
                    used.insert(topic.as_str());
                }
                match sentences.entry(sample.target.as_str()) {
                    Entry::Vacant(vacant) => {
                        vacant.insert(named);
                    }
                    Entry::Occupied(occupied) => {
                        if *occupied.get() != named {
                            bail!("{:?} is in different topics in two formulas", sample.target);
                        }
                    }
                }
            }
        }
        if let Some(topic) = self.topics.iter().find(|topic| !used.contains(topic.id.as_str())) {
            bail!("topic {:?} holds no sentence: a sitting of it would be empty", topic.id);
        }
        Ok(())
    }

    /// The rules a glossary keeps: every line a lemma of the language's
    /// lexicon, written as the lexicon writes it, glossed once and not
    /// emptily.
    ///
    /// A gloss for a lemma the lexicon lacks would be shown for no word of
    /// any text, and a second gloss for one it has would be a coin toss.
    /// A glossary does not have to cover the whole lexicon: a word without a
    /// gloss is shown without one.
    fn validate_glossary(&self) -> Result<()> {
        if self.glossary.is_some() && self.glosses.is_empty() {
            bail!("the glossary {:?} holds no lines", self.glossary.as_deref().unwrap_or_default());
        }
        if self.glosses.is_empty() {
            return Ok(());
        }
        let Some(lexicon) = lexicon::of(&self.target) else {
            bail!("the pack has a glossary, but hilvan has no lexicon of {} to hold it to", self.target);
        };
        let mut seen = HashSet::new();
        for (lemma, gloss) in &self.glosses {
            if lexicon.entry(lemma).is_none_or(|entry| entry.lemma != *lemma) {
                bail!(
                    "the glossary glosses {lemma:?}, which is not a lemma of the {} lexicon as it is written there",
                    self.target
                );
            }
            if gloss.trim().is_empty() {
                bail!("the glossary gives {lemma:?} no gloss");
            }
            if !seen.insert(lemma.as_str()) {
                bail!("the glossary glosses {lemma:?} twice");
            }
        }
        Ok(())
    }

    /// The rules that make the parents a tree the learner can climb.
    ///
    /// Every parent is a formula of the pack, named once, and comes earlier
    /// in its sequence than the child: a parent introduced after its child
    /// would hold the child shut behind something the pack has not taught
    /// yet, and two formulas each waiting on the other would never open. The
    /// order makes both impossible rather than checked for.
    fn validate_parents(&self) -> Result<()> {
        let order: HashMap<&str, i64> = self.formulas.iter().map(|formula| (formula.id.as_str(), formula.order)).collect();
        for formula in &self.formulas {
            let mut named = HashSet::new();
            for parent in &formula.parents {
                if !named.insert(parent.as_str()) {
                    bail!("formula {:?} names its parent {parent:?} twice", formula.id);
                }
                let Some(&parent_order) = order.get(parent.as_str()) else {
                    bail!("formula {:?} stands on {parent:?}, which is not a formula of the pack", formula.id);
                };
                if parent_order >= formula.order {
                    bail!(
                        "formula {:?} stands on {parent:?}, which does not come before it: a parent has to be taught first",
                        formula.id
                    );
                }
            }
        }
        Ok(())
    }

    /// The rules that hold the words to their sentences.
    ///
    /// Every word marked in a sentence is declared, with a gloss; every
    /// declared word is in some sentence, or it could never enter the deck;
    /// and every mark is found in its sentence - the lemma or one of its
    /// forms, by the lexicon of the language. A sentence two formulas share
    /// is one sentence, so it has one translation and one set of words.
    fn validate_words(&self) -> Result<()> {
        let mut declared: HashSet<String> = HashSet::new();
        for word in &self.words {
            if word.lemma.trim().is_empty() {
                bail!("a word has no lemma");
            }
            if word.lemma.split_whitespace().collect::<Vec<_>>().join(" ") != word.lemma {
                bail!("word {:?} is spaced oddly: a phrase is its words with one space between them", word.lemma);
            }
            if word.gloss.trim().is_empty() {
                bail!("word {:?} has no gloss", word.lemma);
            }
            if !declared.insert(word.lemma.to_lowercase()) {
                bail!("two words share the lemma {:?}", word.lemma);
            }
        }

        let lexicon = lexicon::of(&self.target);
        let mut used: HashSet<String> = HashSet::new();
        let mut sentences: HashMap<&str, (&str, BTreeSet<String>, BTreeSet<&str>)> = HashMap::new();
        for formula in &self.formulas {
            for sample in &formula.samples {
                let mut marked = BTreeSet::new();
                for lemma in &sample.words {
                    let key = lemma.to_lowercase();
                    if !declared.contains(&key) {
                        bail!(
                            "formula {:?} marks {lemma:?} in {:?}, but the pack declares no [[word]] for it: a word without a gloss",
                            formula.id,
                            sample.target
                        );
                    }
                    if lexicon::locate(lexicon, &sample.target, lemma).is_none() {
                        bail!(
                            "formula {:?} marks {lemma:?} in {:?}, which holds neither it nor any form of it",
                            formula.id,
                            sample.target
                        );
                    }
                    if !marked.insert(key.clone()) {
                        bail!("formula {:?} marks {lemma:?} twice in {:?}", formula.id, sample.target);
                    }
                    used.insert(key);
                }
                let accepted = validate_accepted(formula, sample)?;
                match sentences.entry(sample.target.as_str()) {
                    Entry::Vacant(vacant) => {
                        vacant.insert((sample.native.as_str(), marked, accepted));
                    }
                    Entry::Occupied(occupied) => {
                        let (native, words, spellings) = occupied.get();
                        if *native != sample.native {
                            bail!(
                                "{:?} is translated two ways, {native:?} and {:?}: a sentence has one meaning",
                                sample.target,
                                sample.native
                            );
                        }
                        if *words != marked {
                            bail!("{:?} is marked with different words in two formulas", sample.target);
                        }
                        if *spellings != accepted {
                            bail!("{:?} accepts different spellings in two formulas", sample.target);
                        }
                    }
                }
            }
        }

        if let Some(word) = self.words.iter().find(|word| !used.contains(&word.lemma.to_lowercase())) {
            bail!(
                "word {:?} is in no sentence: a word enters the deck only inside a sentence, so this one never would",
                word.lemma
            );
        }
        Ok(())
    }

    /// The rules that hold a family of forms together.
    ///
    /// A form without a family cannot be switched to from anywhere, and two
    /// formulas claiming to be the negation of the same shape would make the
    /// switch show one of them at random. Both are pack-editing mistakes, and
    /// both are silent in the drill, which is why they are caught here.
    fn validate_families(&self) -> Result<()> {
        let mut taken: HashSet<(&str, Form)> = HashSet::new();
        for formula in &self.formulas {
            match (formula.family.as_deref(), formula.form) {
                (Some(family), Some(form)) => {
                    if family.trim().is_empty() {
                        bail!("formula {:?} has an empty family", formula.id);
                    }
                    if !taken.insert((family, form)) {
                        bail!("two formulas are the {} of family {family:?}", form.as_str());
                    }
                }
                (Some(family), None) => bail!("formula {:?} is in family {family:?} but says no form", formula.id),
                (None, Some(form)) => bail!("formula {:?} is a {} of nothing: it has no family", formula.id, form.as_str()),
                (None, None) => {}
            }
        }

        // A family of one draws a switch with nothing to switch to. It is
        // always an editing mistake - a sister renamed, or one not written
        // yet - and it is silent in the drill.
        let mut sizes: HashMap<&str, usize> = HashMap::new();
        for family in self.formulas.iter().filter_map(|formula| formula.family.as_deref()) {
            *sizes.entry(family).or_default() += 1;
        }
        if let Some((family, _)) = sizes.iter().find(|(_, count)| **count < 2) {
            bail!("family {family:?} holds one formula: a form with no sisters is a switch to nowhere");
        }
        Ok(())
    }
}

/// The rules that make `say` a sentence rather than a scaffold with gaps.
///
/// Every slot is said - a value shown in the prompt and missing from the
/// answer is a different sentence - every form asked for is on every value of
/// its slot, and every form a value carries is asked for somewhere: a form
/// nobody reads is almost always a misspelt key, and it would otherwise sit
/// there as a word nobody hears.
fn validate_say(formula: &Formula) -> Result<()> {
    let Some(say) = formula.say.as_deref() else {
        if !formula.accept.is_empty() {
            bail!("formula {:?} accepts other answers but has no `say` to be another way of saying", formula.id);
        }
        if formula.slots.is_empty() {
            return Ok(());
        }
        bail!(
            "formula {:?} has slots but no `say`: the pattern {:?} is a scaffold, and a substitution needs a sentence to answer with",
            formula.id,
            formula.pattern
        );
    };
    let mut templates = vec![(
        "`say`",
        Template::parse(say).with_context(|| format!("formula {:?} has an unreadable `say`", formula.id))?,
    )];
    let mut seen = HashSet::from([say]);
    for accepted in &formula.accept {
        if !seen.insert(accepted.as_str()) {
            bail!("formula {:?} accepts {accepted:?} twice, or as its own `say`", formula.id);
        }
        let template = Template::parse(accepted).with_context(|| format!("formula {:?} accepts an unreadable {accepted:?}", formula.id))?;
        templates.push(("`accept`", template));
    }

    let slots: HashSet<&str> = formula.slots.iter().map(|slot| slot.name.as_str()).collect();
    let mut asked: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for (field, template) in &templates {
        for name in template.slots() {
            if !slots.contains(name) {
                bail!("formula {:?} says <{name}> in {field}, but has no slot called {name:?}", formula.id);
            }
        }
        // Every template says every slot: an answer that drops a word the
        // prompt showed is a different sentence, however it is spelt.
        let said = template.slots();
        if let Some(slot) = formula.slots.iter().find(|slot| !said.contains(slot.name.as_str())) {
            bail!(
                "formula {:?} never says its slot {:?} in {field}: the answer would drop a word the prompt showed",
                formula.id,
                slot.name
            );
        }
        for (name, forms) in template.forms() {
            let slot = formula.slots.iter().find(|slot| slot.name == name);
            for value in slot.iter().flat_map(|slot| &slot.values) {
                if let Some(form) = forms.iter().find(|form| !value.forms.contains_key(**form)) {
                    bail!(
                        "value {:?} of slot {name:?} in formula {:?} has no form {form:?}, which {field} asks for",
                        value.target,
                        formula.id
                    );
                }
            }
            asked.entry(name).or_default().extend(forms);
        }
    }

    for slot in &formula.slots {
        let wanted = asked.get(slot.name.as_str()).cloned().unwrap_or_default();
        if let (Some(kind), Some(form)) = (slot.takes, wanted.iter().next()) {
            bail!(
                "slot {:?} of formula {:?} takes the learner's own {} words but asks its value for the form {form:?}, which a word typed in does not carry",
                slot.name,
                formula.id,
                kind.as_str()
            );
        }
        for value in &slot.values {
            if let Some(unused) = value.forms.keys().find(|form| !wanted.contains(form.as_str())) {
                bail!(
                    "value {:?} of slot {:?} in formula {:?} carries a form {unused:?} that no template asks for",
                    value.target,
                    slot.name,
                    formula.id
                );
            }
        }
    }
    Ok(())
}

/// The other spellings a sample accepts: each a sentence of its own, named
/// once and never the sample's own spelling.
fn validate_accepted<'a>(formula: &Formula, sample: &'a Sample) -> Result<BTreeSet<&'a str>> {
    let mut accepted = BTreeSet::new();
    for spelling in &sample.accept {
        if spelling.trim().is_empty() {
            bail!("formula {:?} accepts an empty spelling of {:?}", formula.id, sample.target);
        }
        if spelling == &sample.target || !accepted.insert(spelling.as_str()) {
            bail!("formula {:?} accepts {spelling:?} twice for {:?}", formula.id, sample.target);
        }
    }
    Ok(accepted)
}

/// What a load did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Loaded {
    /// Formulas the pack holds.
    pub formulas: usize,
    /// Words the pack teaches.
    pub words: usize,
    /// Cards created for formulas and words that had none, counting both
    /// directions of a formula - what is genuinely new to the learner.
    pub new_cards: usize,
    /// Whether anything was written at all.
    pub changed: bool,
}

/// Loads a pack into the database, or confirms it is already there.
///
/// Reloading the same version is a no-op. Reloading a changed version
/// replaces the pack's formulas, slots and words, and keeps every card,
/// review and anchor: what the learner has learnt belongs to the formula id
/// and the word id, not to the version of the file it arrived in. Sentences
/// are kept by what they say, so a corrected translation leaves a sentence
/// the same sentence, and a word goes on being heard in it.
///
/// # Errors
///
/// Fails when the database rejects a statement.
pub async fn load(pool: &SqlitePool, pack: &Pack) -> Result<Loaded> {
    let existing: Option<i64> = sqlx::query_scalar("SELECT version FROM pack WHERE id = ?")
        .bind(&pack.id)
        .fetch_optional(pool)
        .await
        .context("failed to look up the pack")?;

    if existing == Some(pack.version) {
        return Ok(Loaded {
            formulas: pack.formulas.len(),
            words: pack.words.len(),
            new_cards: 0,
            changed: false,
        });
    }

    let now = Utc::now().to_rfc3339();
    let mut tx = pool.begin().await.context("failed to open a transaction")?;

    for (code, name) in [(&pack.native, "native"), (&pack.target, "target")] {
        // The name is a placeholder until a language actually needs one; the
        // code is what everything else keys on.
        sqlx::query("INSERT INTO language (code, name, is_native) VALUES (?, ?, ?) ON CONFLICT (code) DO NOTHING")
            .bind(code)
            .bind(code)
            .bind(i64::from(name == "native"))
            .execute(&mut *tx)
            .await
            .context("failed to record a language")?;
    }

    sqlx::query(
        "INSERT INTO pack (id, version, native, target, loaded_at) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (id) DO UPDATE SET version = excluded.version, native = excluded.native,
             target = excluded.target, loaded_at = excluded.loaded_at",
    )
    .bind(&pack.id)
    .bind(pack.version)
    .bind(&pack.native)
    .bind(&pack.target)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .context("failed to record the pack")?;

    // The formulas and words of this pack are replaced wholesale. Slots,
    // links to sentences and marks of words go with them by cascade; cards,
    // reviews and anchors do not, because they key on the formula id and the
    // word id rather than on the row.
    for statement in ["DELETE FROM formula WHERE pack_id = ?", "DELETE FROM word WHERE pack_id = ?"] {
        sqlx::query(statement)
            .bind(&pack.id)
            .execute(&mut *tx)
            .await
            .context("failed to clear the previous version of the pack")?;
    }

    for word in &pack.words {
        sqlx::query("INSERT INTO word (id, pack_id, language, lemma, gloss) VALUES (?, ?, ?, ?, ?)")
            .bind(word_id(&pack.target, &word.lemma))
            .bind(&pack.id)
            .bind(&pack.target)
            .bind(&word.lemma)
            .bind(&word.gloss)
            .execute(&mut *tx)
            .await
            .with_context(|| format!("failed to insert word {}", word.lemma))?;
    }

    for formula in &pack.formulas {
        insert_formula(&mut tx, pack, formula).await?;
    }

    insert_parents(&mut tx, pack).await?;

    insert_topics(&mut tx, pack).await?;

    insert_glossary(&mut tx, pack).await?;

    // A sentence nothing shows any more is gone, and an anchor in it with
    // it: the word is heard in the first sentence it is met in until it is
    // answered again. A formula shows sentences, a text in the reader shows
    // them, and a word taken from a sentence keeps that sentence for itself.
    crate::reading::drop_unshown_sentences(&mut tx).await?;

    // A card per formula per direction and per word, created once. `ON
    // CONFLICT DO NOTHING` is what makes a reload keep the learner's history:
    // a formula drilled for a month keeps its schedule when its wording is
    // corrected, and a word keeps its own when its gloss is.
    let subjects = pack
        .formulas
        .iter()
        .flat_map(|formula| Direction::ALL.map(|direction| (Kind::Formula(direction), formula.id.clone())))
        .chain(pack.words.iter().map(|word| (Kind::Word, word_id(&pack.target, &word.lemma))));
    let mut new_cards = 0;
    for (kind, subject) in subjects {
        let result = sqlx::query(
            "INSERT INTO card (kind, subject_id, state, stability, difficulty, due, reps, lapses)
             VALUES (?, ?, 'new', 0.0, 0.0, ?, 0, 0)
             ON CONFLICT (kind, subject_id) DO NOTHING",
        )
        .bind(kind.as_str())
        .bind(&subject)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .with_context(|| format!("failed to create a card for {subject}"))?;
        new_cards += usize::try_from(result.rows_affected()).unwrap_or(0);
    }

    tx.commit().await.context("failed to commit the pack")?;
    Ok(Loaded {
        formulas: pack.formulas.len(),
        words: pack.words.len(),
        new_cards,
        changed: true,
    })
}

/// Replaces the pack's topics, and puts each sentence in the topics it
/// names.
async fn insert_topics(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, pack: &Pack) -> Result<()> {
    sqlx::query("DELETE FROM topic WHERE pack_id = ?")
        .bind(&pack.id)
        .execute(&mut **tx)
        .await
        .context("failed to clear the previous topics of the pack")?;
    for (position, topic) in pack.topics.iter().enumerate() {
        sqlx::query("INSERT INTO topic (pack_id, id, name, position) VALUES (?, ?, ?, ?)")
            .bind(&pack.id)
            .bind(&topic.id)
            .bind(&topic.name)
            .bind(i64::try_from(position).unwrap_or(i64::MAX))
            .execute(&mut **tx)
            .await
            .with_context(|| format!("failed to insert topic {}", topic.id))?;
    }
    for sample in pack.formulas.iter().flat_map(|formula| &formula.samples) {
        for topic in &sample.topics {
            // `OR IGNORE`: a sentence two formulas share is put in its
            // topics once, and the validator has made sure the two agree.
            sqlx::query(
                "INSERT OR IGNORE INTO sentence_topic (sentence_id, pack_id, topic_id)
                 SELECT id, ?, ? FROM sentence WHERE language = ? AND text = ?",
            )
            .bind(&pack.id)
            .bind(topic)
            .bind(&pack.target)
            .bind(&sample.target)
            .execute(&mut **tx)
            .await
            .with_context(|| format!("failed to put {:?} in the topic {topic}", sample.target))?;
        }
    }
    Ok(())
}

/// Replaces the pack's glossary with the one it carries now.
async fn insert_glossary(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, pack: &Pack) -> Result<()> {
    sqlx::query("DELETE FROM gloss WHERE pack_id = ?")
        .bind(&pack.id)
        .execute(&mut **tx)
        .await
        .context("failed to clear the previous glossary of the pack")?;
    for (lemma, gloss) in &pack.glosses {
        sqlx::query("INSERT INTO gloss (pack_id, word_id, text) VALUES (?, ?, ?)")
            .bind(&pack.id)
            .bind(word_id(&pack.target, lemma))
            .bind(gloss)
            .execute(&mut **tx)
            .await
            .with_context(|| format!("failed to insert the gloss of {lemma}"))?;
    }
    Ok(())
}

/// Links every formula to its parents. After every formula is in: a parent
/// is a row the link points at, and the pack's sequence is not the order of
/// the file.
async fn insert_parents(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, pack: &Pack) -> Result<()> {
    for formula in &pack.formulas {
        for parent in &formula.parents {
            sqlx::query("INSERT INTO formula_parent (formula_id, parent_id) VALUES (?, ?)")
                .bind(&formula.id)
                .bind(parent)
                .execute(&mut **tx)
                .await
                .with_context(|| format!("failed to set {parent} as a parent of {}", formula.id))?;
        }
    }
    Ok(())
}

/// Writes one formula with its sentences, slots and slot values.
async fn insert_formula(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, pack: &Pack, formula: &Formula) -> Result<()> {
    let (pack_id, target) = (pack.id.as_str(), pack.target.as_str());
    sqlx::query(
        "INSERT INTO formula (id, pack_id, target, name, pattern, explanation, position, family, form, say, accept, level)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&formula.id)
    .bind(pack_id)
    .bind(target)
    .bind(&formula.name)
    .bind(&formula.pattern)
    .bind(&formula.explanation)
    .bind(formula.order)
    .bind(formula.family.as_deref())
    .bind(formula.form.map(Form::as_str))
    .bind(formula.say.as_deref())
    .bind(serde_json::to_string(&formula.accept).context("failed to write the answers a formula accepts")?)
    .bind(formula.level.map(Cefr::as_str))
    .execute(&mut **tx)
    .await
    .with_context(|| format!("failed to insert formula {}", formula.id))?;

    for (position, sample) in formula.samples.iter().enumerate() {
        insert_sample(tx, pack, formula, i64::try_from(position).unwrap_or(i64::MAX), sample).await?;
    }

    for (position, slot) in formula.slots.iter().enumerate() {
        let slot_id: i64 = sqlx::query_scalar("INSERT INTO slot (formula_id, name, position, takes) VALUES (?, ?, ?, ?) RETURNING id")
            .bind(&formula.id)
            .bind(&slot.name)
            .bind(i64::try_from(position).unwrap_or(i64::MAX))
            .bind(slot.takes.map(OwnKind::as_str))
            .fetch_one(&mut **tx)
            .await
            .with_context(|| format!("failed to insert slot {} of formula {}", slot.name, formula.id))?;

        for (position, value) in slot.values.iter().enumerate() {
            sqlx::query("INSERT INTO slot_value (slot_id, native, target, position, forms) VALUES (?, ?, ?, ?, ?)")
                .bind(slot_id)
                .bind(&value.native)
                .bind(&value.target)
                .bind(i64::try_from(position).unwrap_or(i64::MAX))
                .bind(serde_json::to_string(&value.forms).context("failed to write the forms of a value")?)
                .execute(&mut **tx)
                .await
                .with_context(|| format!("failed to insert a value of slot {}", slot.name))?;
        }
    }
    Ok(())
}

/// Writes one worked example: the sentence, kept by what it says, its
/// translation, its place among the formula's examples, and its words.
async fn insert_sample(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, pack: &Pack, formula: &Formula, position: i64, sample: &Sample) -> Result<()> {
    // `DO UPDATE` rather than `DO NOTHING`, because only an update hands back
    // the id of the row that was already there - and the spellings it
    // accepts are the pack's to correct, like its translation.
    let sentence: i64 = sqlx::query_scalar(
        "INSERT INTO sentence (language, text, accept) VALUES (?, ?, ?)
         ON CONFLICT (language, text) DO UPDATE SET accept = excluded.accept
         RETURNING id",
    )
    .bind(&pack.target)
    .bind(&sample.target)
    .bind(serde_json::to_string(&sample.accept).context("failed to write the spellings a sentence accepts")?)
    .fetch_one(&mut **tx)
    .await
    .with_context(|| format!("failed to insert the sentence {:?}", sample.target))?;

    sqlx::query(
        "INSERT INTO sentence_translation (sentence_id, language, text) VALUES (?, ?, ?)
         ON CONFLICT (sentence_id, language) DO UPDATE SET text = excluded.text",
    )
    .bind(sentence)
    .bind(&pack.native)
    .bind(&sample.native)
    .execute(&mut **tx)
    .await
    .with_context(|| format!("failed to translate the sentence {:?}", sample.target))?;

    sqlx::query("INSERT INTO formula_sentence (formula_id, sentence_id, position) VALUES (?, ?, ?)")
        .bind(&formula.id)
        .bind(sentence)
        .bind(position)
        .execute(&mut **tx)
        .await
        .with_context(|| format!("failed to attach a sentence to formula {}", formula.id))?;

    let lexicon = lexicon::of(&pack.target);
    for lemma in &sample.words {
        // The validator has found every mark already; a miss here is a pack
        // loaded without being read through `Pack::read`.
        let found = lexicon::locate(lexicon, &sample.target, lemma).with_context(|| format!("{lemma:?} is not in {:?}", sample.target))?;
        // `OR IGNORE`: a sentence two formulas share is marked once, and the
        // validator has made sure the two marks agree.
        sqlx::query("INSERT OR IGNORE INTO sentence_word (sentence_id, word_id, form, start) VALUES (?, ?, ?, ?)")
            .bind(sentence)
            .bind(word_id(&pack.target, lemma))
            .bind(found.text)
            .bind(i64::try_from(found.start).unwrap_or(i64::MAX))
            .execute(&mut **tx)
            .await
            .with_context(|| format!("failed to mark {lemma:?} in {:?}", sample.target))?;
    }
    Ok(())
}

/// Cards whose formula or word no longer exists in any pack.
///
/// Not deleted automatically: a formula or a word that disappears from a
/// pack is usually an editing mistake, and the learner's history is worth
/// more than the tidiness. Reported so a later version can offer the choice.
///
/// A word no pack teaches that the learner holds is not an orphan while its
/// language's lexicon knows it: the inventory declares words of the
/// language, not of a pack. Its card is the learner's, as a card never
/// answered is nobody's - unless the learner took the word from a text,
/// which makes even its new card theirs.
///
/// # Errors
///
/// Fails when the database rejects the query.
pub async fn orphaned_cards(pool: &SqlitePool) -> Result<Vec<String>> {
    let rows = sqlx::query(
        "SELECT DISTINCT kind, subject_id, state FROM card
         WHERE (kind IN ('formula', 'formula-recognise') AND subject_id NOT IN (SELECT id FROM formula))
            OR (kind = 'word' AND subject_id NOT IN (SELECT id FROM word) AND subject_id NOT IN (SELECT word_id FROM pick))
         ORDER BY subject_id",
    )
    .fetch_all(pool)
    .await
    .context("failed to look for orphaned cards")?;
    let mut orphans: Vec<String> = Vec::new();
    for row in rows {
        let subject: String = row.get("subject_id");
        let held = row.get::<String, _>("state") != "new";
        if row.get::<String, _>("kind") == Kind::Word.as_str() && held && crate::words::rank(&subject).is_some() {
            continue;
        }
        if !orphans.contains(&subject) {
            orphans.push(subject);
        }
    }
    Ok(orphans)
}

/// The language being learnt: the target of the first pack loaded. One
/// learner, one language today; a second will be named in each request.
///
/// # Errors
///
/// Fails when the database rejects the query.
pub async fn language_being_learnt(pool: &SqlitePool) -> Result<Option<String>> {
    sqlx::query_scalar("SELECT target FROM pack ORDER BY loaded_at, id LIMIT 1")
        .fetch_optional(pool)
        .await
        .context("failed to find the language being learnt")
}

/// Makes the card every loaded formula and word is owed, new, where it has
/// none: what a load does for its own pack, done for all of them - after
/// the learner model was replaced, say, by one that never met some of them.
/// A word taken from a text is owed one too.
///
/// # Errors
///
/// Fails when the database rejects the statement.
pub async fn give_every_subject_a_card(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, now: DateTime<Utc>) -> Result<u64> {
    let made = sqlx::query(
        "INSERT INTO card (kind, subject_id, state, stability, difficulty, due, reps, lapses)
         SELECT kind, id, 'new', 0.0, 0.0, ?1, 0, 0 FROM (
             SELECT 'formula' AS kind, id FROM formula
             UNION ALL SELECT 'formula-recognise', id FROM formula
             UNION ALL SELECT 'word', id FROM word
             UNION ALL SELECT 'word', word_id FROM pick)
         WHERE true
         ON CONFLICT (kind, subject_id) DO NOTHING",
    )
    .bind(now.to_rfc3339())
    .execute(&mut **tx)
    .await
    .context("failed to give the loaded material its cards")?;
    Ok(made.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn pool() -> SqlitePool {
        let pool = SqlitePool::connect("sqlite::memory:").await.expect("an in-memory database");
        sqlx::migrate!().run(&pool).await.expect("migrations should apply");
        pool
    }

    fn pack_toml(version: i64, name: &str) -> String {
        format!(
            r#"
id = "test-pack"
version = {version}
native = "ru"
target = "en"

[[formula]]
id = "be-present"
name = "{name}"
pattern = "<pronoun> + am/is/are"
say = "<pronoun> is here."
explanation = "explained"
order = 10
family = "be-present"
form = "statement"

  [[formula.sample]]
  native = "prompt"
  target = "I am at home."

  [[formula.slot]]
  name = "pronoun"
  values = [
    {{ native = "one", target = "I" }},
    {{ native = "two", target = "you" }},
  ]

[[formula]]
id = "have-got"
name = "second"
pattern = "<pronoun> + have got"
say = "<pronoun> is here."
explanation = "explained"
order = 20

  [[formula.sample]]
  native = "prompt"
  target = "I have got a car."

  [[formula.slot]]
  name = "pronoun"
  values = [{{ native = "one", target = "I" }}]
"#
        )
    }

    fn parse(toml: &str) -> Pack {
        let pack: Pack = toml::from_str(toml).expect("the fixture should parse");
        pack
    }

    #[test]
    fn the_shipped_pack_is_valid() {
        // The pack that ships with the product is material, and material
        // rots quietly. This is the gate that notices.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("packs/en-from-ru/pack.toml");
        let pack = Pack::read(&path).expect("the shipped pack should load");
        assert_eq!(pack.native, "ru");
        assert_eq!(pack.target, "en");
        assert!(
            pack.formulas.len() >= 25,
            "the starting pack should carry the core of the language, got {} formulas",
            pack.formulas.len()
        );

        let mut positions: Vec<_> = pack.formulas.iter().map(|f| f.order).collect();
        positions.sort_unstable();
        positions.dedup();
        assert_eq!(positions.len(), pack.formulas.len(), "two formulas want the same place in the sequence");

        for formula in &pack.formulas {
            assert!(!formula.explanation.trim().is_empty(), "formula {} has no explanation", formula.id);
            assert!(
                formula.level.is_some(),
                "formula {} is at no level, and the learner's is counted without it",
                formula.id
            );
            assert!(
                formula.samples.len() >= 2,
                "formula {} shows only {} example(s); one is not a pattern",
                formula.id,
                formula.samples.len()
            );
        }
    }

    #[test]
    fn every_sentence_the_shipped_pack_can_say_is_a_sentence() {
        // The answer to a substitution is what the learner hears and, from
        // v0.5, what they type. A leftover scaffold - a "+", an "am/is/are" -
        // would be read aloud as nonsense and accepted as a right answer.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("packs/en-from-ru/pack.toml");
        let pack = Pack::read(&path).expect("the shipped pack should load");
        let mut said = 0;
        for formula in pack.formulas.iter().filter(|formula| !formula.slots.is_empty()) {
            let template = Template::parse(formula.say.as_deref().unwrap()).unwrap();
            let slots: Vec<(&str, Vec<&Value>)> = formula.slots.iter().map(|slot| (slot.name.as_str(), slot.values.iter().collect())).collect();
            let sentences = crate::say::every_sentence(&template, &slots, 10_000);
            assert!(!sentences.is_empty(), "formula {} says nothing", formula.id);
            for sentence in sentences {
                assert!(
                    !sentence.contains(" + ") && !sentence.contains('/') && !sentence.contains('<'),
                    "formula {} says a scaffold: {sentence:?}",
                    formula.id
                );
                assert!(
                    sentence.ends_with(['.', '?', '!']),
                    "formula {} says an unfinished sentence: {sentence:?}",
                    formula.id
                );
                assert!(
                    sentence.starts_with(char::is_uppercase),
                    "formula {} opens in lower case: {sentence:?}",
                    formula.id
                );
                said += 1;
            }
        }
        assert!(said > 500, "the pack should be able to say hundreds of sentences, said {said}");
    }

    fn with_say(say: Option<&str>, values: &str) -> Pack {
        let say = say
            .map(|say| {
                format!(
                    "say = \"{say}\"
"
                )
            })
            .unwrap_or_default();
        parse(&format!(
            r#"
id = "t"
version = 1
native = "ru"
target = "en"

[[formula]]
id = "be"
name = "n"
pattern = "<pronoun> + am/is/are + <rest>"
{say}explanation = "e"
order = 10

  [[formula.sample]]
  native = "a"
  target = "I am here."

  [[formula.slot]]
  name = "pronoun"
  values = [{values}]

  [[formula.slot]]
  name = "rest"
  values = [{{ native = "x", target = "here" }}]
"#
        ))
    }

    const AGREEING: &str = r#"{ native = "я", target = "I", be = "am" }, { native = "он", target = "he", be = "is" }"#;

    #[test]
    fn a_well_formed_say_is_accepted() {
        with_say(Some("<pronoun> <pronoun:be> <rest>."), AGREEING)
            .validate()
            .expect("a complete template should pass");
    }

    #[test]
    fn a_formula_with_slots_and_no_say_is_rejected() {
        let error = with_say(None, AGREEING).validate().unwrap_err();
        assert!(format!("{error:#}").contains("no `say`"), "{error:#}");
    }

    #[test]
    fn a_say_naming_a_slot_that_is_not_there_is_rejected() {
        let error = with_say(Some("<pronoun> <pronoun:be> <place>."), AGREEING).validate().unwrap_err();
        assert!(format!("{error:#}").contains("no slot called \"place\""), "{error:#}");
    }

    #[test]
    fn a_say_that_drops_a_slot_is_rejected() {
        let error = with_say(Some("<pronoun> <pronoun:be> fine."), AGREEING).validate().unwrap_err();
        assert!(format!("{error:#}").contains("never says its slot \"rest\""), "{error:#}");
    }

    #[test]
    fn a_value_missing_a_form_is_rejected() {
        let values = r#"{ native = "я", target = "I", be = "am" }, { native = "он", target = "he" }"#;
        let error = with_say(Some("<pronoun> <pronoun:be> <rest>."), values).validate().unwrap_err();
        assert!(format!("{error:#}").contains("has no form \"be\""), "{error:#}");
    }

    #[test]
    fn a_form_nobody_asks_for_is_rejected() {
        // Almost always a misspelt key: `bee = "is"` would otherwise sit there
        // while the sentence went without it.
        let values = r#"{ native = "я", target = "I", be = "am" }, { native = "он", target = "he", be = "is", bee = "is" }"#;
        let error = with_say(Some("<pronoun> <pronoun:be> <rest>."), values).validate().unwrap_err();
        assert!(format!("{error:#}").contains("\"bee\" that no template asks for"), "{error:#}");
    }

    #[tokio::test]
    async fn say_and_forms_reach_the_database() {
        let pool = pool().await;
        load(&pool, &with_say(Some("<pronoun> <pronoun:be> <rest>."), AGREEING)).await.unwrap();
        let formula = crate::study::formula(&pool, "be").await.unwrap();
        assert_eq!(formula.say.as_deref(), Some("<pronoun> <pronoun:be> <rest>."));
        assert_eq!(formula.slots[0].values[1].forms.get("be").map(String::as_str), Some("is"));
    }

    #[test]
    fn a_pack_with_no_formulas_is_rejected() {
        let pack = parse("id = \"empty\"\nversion = 1\nnative = \"ru\"\ntarget = \"en\"\n");
        assert!(pack.validate().is_err(), "an empty pack would load as a working tutor with nothing to drill");
    }

    #[test]
    fn a_formula_with_no_sample_is_rejected() {
        let toml = r#"
id = "p"
version = 1
native = "ru"
target = "en"

[[formula]]
id = "f"
name = "n"
pattern = "x"
explanation = "e"
order = 1
"#;
        let error = parse(toml).validate().unwrap_err().to_string();
        assert!(error.contains("no sample"), "{error}");
    }

    #[test]
    fn a_slot_the_pattern_never_mentions_is_rejected() {
        // The drill substitutes by placeholder; a slot the pattern does not
        // name would be loaded, stored, and never used.
        let toml = r#"
id = "p"
version = 1
native = "ru"
target = "en"

[[formula]]
id = "f"
name = "n"
pattern = "<pronoun> + am"
say = "<pronoun> is here."
explanation = "e"
order = 1

  [[formula.sample]]
  native = "a"
  target = "b"

  [[formula.slot]]
  name = "verb"
  values = [{ native = "a", target = "b" }]
"#;
        let error = parse(toml).validate().unwrap_err().to_string();
        assert!(error.contains("<verb>"), "{error}");
    }

    #[test]
    fn a_form_with_no_family_is_rejected() {
        // A form nobody can switch to: the drill would never show it.
        let toml = r#"
id = "p"
version = 1
native = "ru"
target = "en"

[[formula]]
id = "f"
name = "n"
pattern = "x"
explanation = "e"
order = 1
form = "negation"
  [[formula.sample]]
  native = "a"
  target = "b"
"#;
        let error = parse(toml).validate().unwrap_err().to_string();
        assert!(error.contains("no family"), "{error}");
    }

    #[test]
    fn a_family_with_no_form_is_rejected() {
        let toml = r#"
id = "p"
version = 1
native = "ru"
target = "en"

[[formula]]
id = "f"
name = "n"
pattern = "x"
explanation = "e"
order = 1
family = "be-present"
  [[formula.sample]]
  native = "a"
  target = "b"
"#;
        let error = parse(toml).validate().unwrap_err().to_string();
        assert!(error.contains("no form"), "{error}");
    }

    #[test]
    fn two_formulas_claiming_the_same_form_are_rejected() {
        // The switch would show one of the two at random, and which one would
        // depend on row order.
        let toml = r#"
id = "p"
version = 1
native = "ru"
target = "en"

[[formula]]
id = "one"
name = "n"
pattern = "x"
explanation = "e"
order = 1
family = "be-present"
form = "question"
  [[formula.sample]]
  native = "a"
  target = "b"

[[formula]]
id = "two"
name = "n"
pattern = "x"
explanation = "e"
order = 2
family = "be-present"
form = "question"
  [[formula.sample]]
  native = "a"
  target = "b"
"#;
        let error = parse(toml).validate().unwrap_err().to_string();
        assert!(error.contains("question"), "{error}");
    }

    #[test]
    fn a_family_of_one_is_rejected() {
        // A switch with nothing to switch to: always a sister renamed or not
        // written yet, and silent in the drill.
        let toml = r#"
id = "p"
version = 1
native = "ru"
target = "en"

[[formula]]
id = "only"
name = "n"
pattern = "x"
explanation = "e"
order = 1
family = "be-present"
form = "statement"
  [[formula.sample]]
  native = "a"
  target = "b"
"#;
        let error = parse(toml).validate().unwrap_err().to_string();
        assert!(error.contains("one formula"), "{error}");
    }

    #[test]
    fn a_formula_with_no_family_at_all_is_fine() {
        // "Let's go" is nobody's negation. Most of a pack is like this at
        // first, and requiring a family would force made-up groupings.
        let toml = r#"
id = "p"
version = 1
native = "ru"
target = "en"

[[formula]]
id = "lets"
name = "n"
pattern = "Let's + x"
explanation = "e"
order = 1
  [[formula.sample]]
  native = "a"
  target = "b"
"#;
        parse(toml).validate().expect("a formula without a family should load");
    }

    #[tokio::test]
    async fn a_family_and_a_form_reach_the_database() {
        let pool = pool().await;
        load(&pool, &parse(&pack_toml(1, "first"))).await.unwrap();

        let (family, form): (Option<String>, Option<String>) = sqlx::query_as("SELECT family, form FROM formula WHERE id = 'be-present'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!((family.as_deref(), form.as_deref()), (Some("be-present"), Some("statement")));

        let (family, form): (Option<String>, Option<String>) = sqlx::query_as("SELECT family, form FROM formula WHERE id = 'have-got'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!((family, form), (None, None), "a formula with no family should not invent one");
    }

    #[test]
    fn forms_survive_the_round_trip_through_the_database() {
        for form in [Form::Statement, Form::Negation, Form::Question] {
            assert_eq!(Form::parse(form.as_str()).unwrap(), form);
        }
        assert!(Form::parse("exclamation").is_err());
    }

    #[test]
    fn two_formulas_with_the_same_id_are_rejected() {
        let toml = r#"
id = "p"
version = 1
native = "ru"
target = "en"

[[formula]]
id = "same"
name = "one"
pattern = "x"
explanation = "e"
order = 1
  [[formula.sample]]
  native = "a"
  target = "b"

[[formula]]
id = "same"
name = "two"
pattern = "x"
explanation = "e"
order = 2
  [[formula.sample]]
  native = "a"
  target = "b"
"#;
        let error = parse(toml).validate().unwrap_err().to_string();
        assert!(error.contains("share the id"), "{error}");
    }

    #[tokio::test]
    async fn loading_fills_the_database() {
        let pool = pool().await;
        let loaded = load(&pool, &parse(&pack_toml(1, "first"))).await.unwrap();
        assert_eq!(loaded.formulas, 2);
        assert_eq!(loaded.new_cards, 4, "each formula should get a card in each direction");
        assert!(loaded.changed);

        let formulas: i64 = sqlx::query_scalar("SELECT count(*) FROM formula").fetch_one(&pool).await.unwrap();
        let samples: i64 = sqlx::query_scalar("SELECT count(*) FROM formula_sentence").fetch_one(&pool).await.unwrap();
        let values: i64 = sqlx::query_scalar("SELECT count(*) FROM slot_value").fetch_one(&pool).await.unwrap();
        assert_eq!((formulas, samples, values), (2, 2, 3));
    }

    #[tokio::test]
    async fn loading_the_same_pack_twice_changes_nothing() {
        // The load command is run by a container on every start; a second run
        // must not duplicate a single row.
        let pool = pool().await;
        let pack = parse(&pack_toml(1, "first"));
        load(&pool, &pack).await.unwrap();

        let second = load(&pool, &pack).await.unwrap();
        assert!(!second.changed, "an unchanged pack should not be rewritten");
        assert_eq!(second.new_cards, 0);

        let formulas: i64 = sqlx::query_scalar("SELECT count(*) FROM formula").fetch_one(&pool).await.unwrap();
        let cards: i64 = sqlx::query_scalar("SELECT count(*) FROM card").fetch_one(&pool).await.unwrap();
        assert_eq!((formulas, cards), (2, 4), "a reload duplicated rows");
    }

    #[tokio::test]
    async fn a_changed_pack_keeps_what_the_learner_has_learnt() {
        // The reason cards key on the formula id: correcting a formula's
        // wording must not reset a month of drilling it.
        let pool = pool().await;
        load(&pool, &parse(&pack_toml(1, "first"))).await.unwrap();
        sqlx::query("UPDATE card SET state = 'sewn', reps = 9 WHERE kind = 'formula' AND subject_id = 'be-present'")
            .execute(&pool)
            .await
            .unwrap();

        let reloaded = load(&pool, &parse(&pack_toml(2, "corrected"))).await.unwrap();
        assert!(reloaded.changed);
        assert_eq!(reloaded.new_cards, 0, "a rewording is not a new formula");

        let name: String = sqlx::query_scalar("SELECT name FROM formula WHERE id = 'be-present'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(name, "corrected", "the new wording should have replaced the old");

        let (state, reps): (String, i64) = sqlx::query_as("SELECT state, reps FROM card WHERE kind = 'formula' AND subject_id = 'be-present'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!((state.as_str(), reps), ("sewn", 9), "the reload wiped the learner's progress");

        let samples: i64 = sqlx::query_scalar("SELECT count(*) FROM formula_sentence").fetch_one(&pool).await.unwrap();
        assert_eq!(samples, 2, "the previous version's samples were left behind");
    }

    #[tokio::test]
    async fn a_formula_dropped_from_a_pack_is_reported_not_deleted() {
        let pool = pool().await;
        load(&pool, &parse(&pack_toml(1, "first"))).await.unwrap();

        let mut shrunk = parse(&pack_toml(2, "first"));
        shrunk.formulas.retain(|formula| formula.id != "have-got");
        load(&pool, &shrunk).await.unwrap();

        assert_eq!(
            orphaned_cards(&pool).await.unwrap(),
            vec!["have-got".to_string()],
            "a formula with cards in two directions should be reported once"
        );
        let cards: i64 = sqlx::query_scalar("SELECT count(*) FROM card").fetch_one(&pool).await.unwrap();
        assert_eq!(cards, 4, "a card was deleted along with its formula");
    }

    /// A pack of two formulas whose examples teach words: "doctor" in three
    /// sentences across both, "go" by its past.
    fn worded(version: i64, doctor_gloss: &str, translation: &str) -> Pack {
        parse(&format!(
            r#"
id = "w"
version = {version}
native = "ru"
target = "en"

[[formula]]
id = "be"
name = "n"
pattern = "x"
explanation = "e"
order = 10

  [[formula.sample]]
  native = "{translation}"
  target = "He is a doctor."
  words = ["doctor"]

  [[formula.sample]]
  native = "Она пошла к врачу."
  target = "She went to the doctor."
  words = ["go", "doctor"]

[[formula]]
id = "past"
name = "n"
pattern = "y"
explanation = "e"
order = 20

  [[formula.sample]]
  native = "Врачи заняты."
  target = "The doctors are busy."
  words = ["doctor"]

[[word]]
lemma = "doctor"
gloss = "{doctor_gloss}"

[[word]]
lemma = "go"
gloss = "идти"
"#
        ))
    }

    fn with_words(words: &str, marks: &str) -> Pack {
        parse(&format!(
            r#"
id = "w"
version = 1
native = "ru"
target = "en"

[[formula]]
id = "be"
name = "n"
pattern = "x"
explanation = "e"
order = 10

  [[formula.sample]]
  native = "Он врач."
  target = "He is a doctor."
  words = [{marks}]

{words}
"#
        ))
    }

    const DOCTOR: &str = "[[word]]\nlemma = \"doctor\"\ngloss = \"врач\"\n";

    #[test]
    fn the_shipped_pack_teaches_words_its_language_knows() {
        // The typo guard: a lemma the lexicon has never heard of is almost
        // always misspelt, and it would sit in the deck with no level and no
        // transcription.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("packs/en-from-ru/pack.toml");
        let pack = Pack::read(&path).expect("the shipped pack should load");
        let english = lexicon::of("en").unwrap();
        for word in &pack.words {
            // A phrase is as well spelt as each of its words.
            for part in word.lemma.split(' ') {
                assert!(english.entry(part).is_some(), "{part:?} of {:?} is not a word the lexicon knows", word.lemma);
            }
        }
        let phrases = pack.words.iter().filter(|word| word.lemma.contains(' ')).count();
        assert!(phrases >= 8, "the pack teaches collocations and phrasal verbs as words, {phrases} of them");
        assert!(
            pack.words.len() >= 120,
            "the formulas' sentences should carry a vocabulary, the pack marks {} words",
            pack.words.len()
        );
    }

    #[test]
    fn the_shipped_glossary_glosses_every_lemma_of_the_lexicon() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("packs/en-from-ru/pack.toml");
        let pack = Pack::read(&path).expect("the shipped pack should load with its glossary");
        let english = lexicon::of("en").unwrap();
        let glossed: HashSet<&str> = pack.glosses.iter().map(|(lemma, _)| lemma.as_str()).collect();
        let missing: Vec<&str> = english
            .entries()
            .map(|entry| entry.lemma.as_str())
            .filter(|lemma| !glossed.contains(lemma))
            .take(10)
            .collect();
        assert!(missing.is_empty(), "the reader would show these without a meaning: {missing:?}");
        // The learner's own language, never the code's: a gloss with no
        // Cyrillic in it is a word left untranslated.
        let untranslated: Vec<&(String, String)> = pack
            .glosses
            .iter()
            .filter(|(_, gloss)| !gloss.chars().any(|ch| ('\u{0400}'..='\u{04FF}').contains(&ch)))
            .take(10)
            .collect();
        assert!(untranslated.is_empty(), "{untranslated:?}");
    }

    fn glossed(lines: &str) -> Result<()> {
        let mut pack = worded(1, "врач", "Он врач.");
        pack.glossary = Some("glossary.tsv".to_string());
        pack.glosses = read_glossary(lines)?;
        pack.validate()
    }

    #[test]
    fn a_glossary_holds_to_the_lexicon_once_a_lemma() {
        glossed("# a comment\n\nhouse\tдом\nI\tя\n").expect("a lemma as the lexicon writes it");
        for (lines, complaint) in [
            ("zxqv\tчто-то\n", "not a lemma"),
            ("houses\tдома\n", "not a lemma"),
            ("i\tя\n", "not a lemma"),
            ("house\tдом\nhouse\tздание\n", "twice"),
            ("house\t \n", "no gloss"),
            ("house дом\n", "line 1"),
            ("# only a comment\n", "holds no lines"),
        ] {
            let error = glossed(lines).unwrap_err();
            assert!(format!("{error:#}").contains(complaint), "{lines:?}: {error:#}");
        }
    }

    #[test]
    fn a_word_marked_by_one_of_its_forms_is_accepted() {
        worded(1, "врач", "Он врач.").validate().expect("went is a form of go, doctors of doctor");
    }

    #[test]
    fn a_mark_without_a_declared_word_is_rejected() {
        let error = with_words("", "\"doctor\"").validate().unwrap_err();
        assert!(format!("{error:#}").contains("declares no [[word]]"), "{error:#}");
    }

    #[test]
    fn a_mark_the_sentence_does_not_hold_is_rejected() {
        let words = format!("{DOCTOR}[[word]]\nlemma = \"nurse\"\ngloss = \"медсестра\"\n");
        let error = with_words(&words, "\"doctor\", \"nurse\"").validate().unwrap_err();
        assert!(format!("{error:#}").contains("holds neither it nor any form of it"), "{error:#}");
    }

    #[test]
    fn a_word_in_no_sentence_is_rejected() {
        // It could never enter the deck: words come in only inside a sentence.
        let words = format!("{DOCTOR}[[word]]\nlemma = \"nurse\"\ngloss = \"медсестра\"\n");
        let error = with_words(&words, "\"doctor\"").validate().unwrap_err();
        assert!(format!("{error:#}").contains("\"nurse\" is in no sentence"), "{error:#}");
    }

    #[test]
    fn a_word_without_a_gloss_or_spaced_oddly_is_rejected() {
        let error = with_words("[[word]]\nlemma = \"doctor\"\ngloss = \" \"\n", "\"doctor\"")
            .validate()
            .unwrap_err();
        assert!(format!("{error:#}").contains("no gloss"), "{error:#}");
        let error = with_words("[[word]]\nlemma = \"a  doctor\"\ngloss = \"врач\"\n", "\"a  doctor\"")
            .validate()
            .unwrap_err();
        assert!(format!("{error:#}").contains("spaced oddly"), "{error:#}");
        let error = with_words(&format!("{DOCTOR}[[word]]\nlemma = \"Doctor\"\ngloss = \"доктор\"\n"), "\"doctor\"")
            .validate()
            .unwrap_err();
        assert!(format!("{error:#}").contains("share the lemma"), "{error:#}");
    }

    #[test]
    fn a_phrase_is_a_word_found_by_its_own_words() {
        // "is a doctor": be in its form, a, doctor - a collocation of three.
        let pack = with_words("[[word]]\nlemma = \"be a doctor\"\ngloss = \"быть врачом\"\n", "\"be a doctor\"");
        pack.validate().expect("a phrase found in its sentence is a word like any other");
        let error = with_words("[[word]]\nlemma = \"be a nurse\"\ngloss = \"быть медсестрой\"\n", "\"be a nurse\"")
            .validate()
            .unwrap_err();
        assert!(format!("{error:#}").contains("holds neither it nor any form of it"), "{error:#}");
    }

    #[tokio::test]
    async fn a_phrase_is_marked_from_its_first_word_to_its_last() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&pool).await.unwrap();
        let pack = with_words("[[word]]\nlemma = \"be a doctor\"\ngloss = \"быть врачом\"\n", "\"be a doctor\"");
        load(&pool, &pack).await.unwrap();
        let (form, start): (String, i64) = sqlx::query_as("SELECT form, start FROM sentence_word WHERE word_id = 'en:be a doctor'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!((form.as_str(), start), ("is a doctor", 3));
    }

    fn topical(topics: &str, named: &str) -> Pack {
        parse(&format!(
            r#"
id = "w"
version = 1
native = "ru"
target = "en"
{topics}

[[formula]]
id = "be"
name = "n"
pattern = "x"
explanation = "e"
order = 10

  [[formula.sample]]
  native = "Он врач."
  target = "He is a doctor."
  topics = [{named}]
"#
        ))
    }

    #[tokio::test]
    async fn a_sentence_is_put_in_the_topics_it_names() {
        let food = "[[topic]]\nid = \"work\"\nname = \"Work\"\n\n[[topic]]\nid = \"people\"\nname = \"People\"\n";
        let pack = topical(food, "\"work\", \"people\"");
        pack.validate().unwrap();
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&pool).await.unwrap();
        load(&pool, &pack).await.unwrap();
        let topics: Vec<String> = sqlx::query_scalar("SELECT topic_id FROM sentence_topic ORDER BY topic_id")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(topics, ["people", "work"]);

        let mut fewer = topical("[[topic]]\nid = \"work\"\nname = \"Work\"\n", "\"work\"");
        fewer.version = 2;
        load(&pool, &fewer).await.unwrap();
        let topics: Vec<String> = sqlx::query_scalar("SELECT topic_id FROM sentence_topic").fetch_all(&pool).await.unwrap();
        assert_eq!(topics, ["work"], "a reload puts the sentence in the topics it names now");
    }

    #[test]
    fn a_topic_undeclared_doubled_or_empty_is_rejected() {
        let work = "[[topic]]\nid = \"work\"\nname = \"Work\"\n";
        let error = topical(work, "\"food\"").validate().unwrap_err();
        assert!(format!("{error:#}").contains("does not declare"), "{error:#}");
        let error = topical(work, "\"work\", \"work\"").validate().unwrap_err();
        assert!(format!("{error:#}").contains("twice"), "{error:#}");
        let error = topical(&format!("{work}\n[[topic]]\nid = \"food\"\nname = \"Food\"\n"), "\"work\"")
            .validate()
            .unwrap_err();
        assert!(format!("{error:#}").contains("holds no sentence"), "{error:#}");
        let error = topical(&format!("{work}\n{work}"), "\"work\"").validate().unwrap_err();
        assert!(format!("{error:#}").contains("share the id"), "{error:#}");
    }

    #[test]
    fn a_sentence_translated_two_ways_is_rejected() {
        // Two formulas showing one sentence show one sentence: it cannot mean
        // two things.
        let mut pack = worded(1, "врач", "Он врач.");
        let mut copy = pack.formulas[0].samples[0].clone();
        copy.native = "Он доктор.".to_string();
        pack.formulas[1].samples.push(copy);
        let error = pack.validate().unwrap_err();
        assert!(format!("{error:#}").contains("translated two ways"), "{error:#}");
    }

    #[tokio::test]
    async fn a_word_in_three_sentences_is_one_card_with_three_contexts() {
        // Duplicates merge by what the word is, not by where it was met.
        let pool = pool().await;
        let loaded = load(&pool, &worded(1, "врач", "Он врач.")).await.unwrap();
        assert_eq!(loaded.words, 2);
        assert_eq!(loaded.new_cards, 2 * 2 + 2, "two formulas both ways, and two words");

        let cards: i64 = sqlx::query_scalar("SELECT count(*) FROM card WHERE kind = 'word' AND subject_id = 'en:doctor'")
            .fetch_one(&pool)
            .await
            .unwrap();
        let contexts: i64 = sqlx::query_scalar("SELECT count(*) FROM sentence_word WHERE word_id = 'en:doctor'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!((cards, contexts), (1, 3));

        let (form, start): (String, i64) = sqlx::query_as("SELECT form, start FROM sentence_word WHERE word_id = 'en:go'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            (form.as_str(), start),
            ("went", 4),
            "the word should be marked where it stands, as it is spelt there"
        );
    }

    #[tokio::test]
    async fn a_reload_keeps_a_sentence_and_its_anchor_when_only_the_wording_around_it_changes() {
        // A corrected gloss or translation must not move the sentence a word
        // is heard in.
        let pool = pool().await;
        load(&pool, &worded(1, "врач", "Он врач.")).await.unwrap();
        let sentence: i64 = sqlx::query_scalar("SELECT id FROM sentence WHERE text = 'He is a doctor.'")
            .fetch_one(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO anchor (word_id, sentence_id) VALUES ('en:doctor', ?)")
            .bind(sentence)
            .execute(&pool)
            .await
            .unwrap();

        load(&pool, &worded(2, "врач, доктор", "Он - врач.")).await.unwrap();
        let (anchor, translation): (i64, String) = sqlx::query_as(
            "SELECT a.sentence_id, t.text FROM anchor a JOIN sentence_translation t ON t.sentence_id = a.sentence_id WHERE a.word_id = 'en:doctor'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(anchor, sentence, "the anchor moved to another sentence");
        assert_eq!(translation, "Он - врач.", "the corrected translation should have replaced the old one");
        let gloss: String = sqlx::query_scalar("SELECT gloss FROM word WHERE id = 'en:doctor'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(gloss, "врач, доктор");
        let marks: i64 = sqlx::query_scalar("SELECT count(*) FROM sentence_word").fetch_one(&pool).await.unwrap();
        assert_eq!(marks, 4, "a reload duplicated or lost the marks of words");
    }

    #[tokio::test]
    async fn a_sentence_the_pack_drops_takes_its_anchor_with_it() {
        let pool = pool().await;
        load(&pool, &worded(1, "врач", "Он врач.")).await.unwrap();
        sqlx::query("INSERT INTO anchor (word_id, sentence_id) SELECT 'en:doctor', id FROM sentence WHERE text = 'The doctors are busy.'")
            .execute(&pool)
            .await
            .unwrap();

        let mut shrunk = worded(2, "врач", "Он врач.");
        shrunk.formulas[1].samples[0] = Sample {
            native: "Они заняты.".to_string(),
            target: "They are busy.".to_string(),
            words: Vec::new(),
            accept: Vec::new(),
            topics: Vec::new(),
        };
        load(&pool, &shrunk).await.unwrap();

        let gone: i64 = sqlx::query_scalar("SELECT count(*) FROM sentence WHERE text = 'The doctors are busy.'")
            .fetch_one(&pool)
            .await
            .unwrap();
        let anchors: i64 = sqlx::query_scalar("SELECT count(*) FROM anchor").fetch_one(&pool).await.unwrap();
        assert_eq!((gone, anchors), (0, 0), "a sentence nobody shows, or an anchor in it, was left behind");
    }

    /// Three formulas: `be` stands alone, `want` on `be`, `like` on both.
    fn tree(want_parents: &str, like_parents: &str) -> String {
        format!(
            r#"
id = "tree"
version = 1
native = "ru"
target = "en"

[[formula]]
id = "be"
name = "n"
pattern = "x"
explanation = "e"
order = 10
  [[formula.sample]]
  native = "a"
  target = "I am here."

[[formula]]
id = "want"
name = "n"
pattern = "x"
explanation = "e"
order = 20
parents = [{want_parents}]
  [[formula.sample]]
  native = "b"
  target = "I want tea."

[[formula]]
id = "like"
name = "n"
pattern = "x"
explanation = "e"
order = 30
parents = [{like_parents}]
  [[formula.sample]]
  native = "c"
  target = "I would like tea."
"#
        )
    }

    #[test]
    fn a_tree_of_parents_is_accepted() {
        parse(&tree(r#""be""#, r#""be", "want""#))
            .validate()
            .expect("parents earlier in the sequence should load");
    }

    #[test]
    fn a_parent_that_is_not_there_or_not_earlier_or_named_twice_is_rejected() {
        let error = parse(&tree(r#""bee""#, "")).validate().unwrap_err();
        assert!(format!("{error:#}").contains("not a formula of the pack"), "{error:#}");
        // A parent taught after its child would hold the child shut; a
        // formula its own parent never opens at all.
        let error = parse(&tree(r#""like""#, "")).validate().unwrap_err();
        assert!(format!("{error:#}").contains("does not come before it"), "{error:#}");
        let error = parse(&tree(r#""want""#, "")).validate().unwrap_err();
        assert!(format!("{error:#}").contains("does not come before it"), "{error:#}");
        let error = parse(&tree(r#""be", "be""#, "")).validate().unwrap_err();
        assert!(format!("{error:#}").contains("twice"), "{error:#}");
    }

    #[tokio::test]
    async fn parents_reach_the_database_and_a_reload_replaces_them() {
        let pool = pool().await;
        load(&pool, &parse(&tree(r#""be""#, r#""be", "want""#))).await.unwrap();
        let links: Vec<(String, String)> = sqlx::query_as("SELECT formula_id, parent_id FROM formula_parent ORDER BY formula_id, parent_id")
            .fetch_all(&pool)
            .await
            .unwrap();
        let links: Vec<(&str, &str)> = links.iter().map(|(child, parent)| (child.as_str(), parent.as_str())).collect();
        assert_eq!(links, vec![("like", "be"), ("like", "want"), ("want", "be")]);

        let mut changed = parse(&tree(r#""be""#, r#""want""#));
        changed.version = 2;
        load(&pool, &changed).await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM formula_parent").fetch_one(&pool).await.unwrap();
        assert_eq!(count, 2, "a reload kept a parent the pack no longer names");
    }

    #[test]
    fn an_accepted_template_is_held_to_the_rules_of_say() {
        let with = |accept: &str, values: &str| {
            let mut pack = with_say(Some("<pronoun> <pronoun:be> <rest>."), values);
            pack.formulas[0].accept = vec![accept.to_string()];
            pack.validate()
        };
        let short = r#"{ native = "я", target = "I", be = "am", be-short = "I'm" }, { native = "он", target = "he", be = "is", be-short = "he's" }"#;
        with("<pronoun:be-short> <rest>.", short).expect("a contraction carried by the values should be accepted");

        // The form only an accepted template asks for is asked for.
        let error = with("<pronoun:be-short> <rest>.", AGREEING).unwrap_err();
        assert!(format!("{error:#}").contains("has no form \"be-short\", which `accept` asks for"), "{error:#}");
        let error = with("<pronoun:be-short>.", short).unwrap_err();
        assert!(format!("{error:#}").contains("never says its slot \"rest\" in `accept`"), "{error:#}");
        let error = with("<pronoun:be-short> <place>.", short).unwrap_err();
        assert!(format!("{error:#}").contains("no slot called \"place\""), "{error:#}");
        let error = with("<pronoun> <pronoun:be> <rest>.", AGREEING).unwrap_err();
        assert!(format!("{error:#}").contains("twice, or as its own `say`"), "{error:#}");
    }

    #[test]
    fn a_slot_that_takes_own_words_asks_no_form_of_them() {
        let mut pack = with_say(Some("<pronoun> <pronoun:be> <rest>."), AGREEING);
        pack.formulas[0].slots[1].takes = Some(OwnKind::Noun);
        pack.validate().expect("a plain slot can take the learner's words");
        pack.formulas[0].slots[0].takes = Some(OwnKind::Noun);
        let error = pack.validate().unwrap_err();
        assert!(format!("{error:#}").contains("asks its value for the form \"be\""), "{error:#}");
    }

    #[test]
    fn a_slot_holding_the_same_value_twice_is_rejected() {
        let values = r#"{ native = "я", target = "I", be = "am" }, { native = "я сам", target = "I", be = "am" }"#;
        let error = with_say(Some("<pronoun> <pronoun:be> <rest>."), values).validate().unwrap_err();
        assert!(format!("{error:#}").contains("holds \"I\" twice"), "{error:#}");
    }

    #[test]
    fn a_sentence_accepts_its_spellings_once_and_the_same_everywhere() {
        let mut pack = worded(1, "врач", "Он врач.");
        pack.formulas[0].samples[0].accept = vec!["He's a doctor.".to_string()];
        pack.validate().expect("another spelling of a sentence should be accepted");

        pack.formulas[0].samples[0].accept = vec!["He is a doctor.".to_string()];
        assert!(format!("{:#}", pack.validate().unwrap_err()).contains("twice"));

        // Shown by a second formula without the spelling: one sentence, two
        // answers to whether "He's" is right.
        let mut pack = worded(1, "врач", "Он врач.");
        pack.formulas[0].samples[0].accept = vec!["He's a doctor.".to_string()];
        let copy = Sample {
            accept: Vec::new(),
            ..pack.formulas[0].samples[0].clone()
        };
        pack.formulas[1].samples.push(copy);
        assert!(format!("{:#}", pack.validate().unwrap_err()).contains("accepts different spellings"));
    }

    #[tokio::test]
    async fn accepted_answers_and_own_word_slots_reach_the_database() {
        let pool = pool().await;
        let short = r#"{ native = "я", target = "I", be = "am", be-short = "I'm" }"#;
        let mut pack = with_say(Some("<pronoun> <pronoun:be> <rest>."), short);
        pack.formulas[0].accept = vec!["<pronoun:be-short> <rest>.".to_string()];
        pack.formulas[0].samples[0].accept = vec!["I'm here.".to_string()];
        pack.formulas[0].slots[1].takes = Some(OwnKind::Noun);
        load(&pool, &pack).await.unwrap();

        let formula = crate::study::formula(&pool, "be").await.unwrap();
        assert_eq!(formula.accept, vec!["<pronoun:be-short> <rest>."]);
        assert_eq!(formula.samples[0].accept, vec!["I'm here."]);
        assert_eq!(formula.slots[1].takes, Some(OwnKind::Noun));
        assert_eq!(formula.slots[0].takes, None);
    }

    #[test]
    fn every_answer_the_shipped_pack_accepts_is_a_sentence() {
        // The accepted templates are answers a learner's typing is held
        // against: a scaffold left in one would mark a right answer wrong.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("packs/en-from-ru/pack.toml");
        let pack = Pack::read(&path).expect("the shipped pack should load");
        let mut accepted = 0;
        for formula in &pack.formulas {
            let slots: Vec<(&str, Vec<&Value>)> = formula.slots.iter().map(|slot| (slot.name.as_str(), slot.values.iter().collect())).collect();
            let mut sentences: Vec<String> = Vec::new();
            for template in &formula.accept {
                sentences.extend(crate::say::every_sentence(&Template::parse(template).unwrap(), &slots, 10_000));
            }
            sentences.extend(formula.samples.iter().flat_map(|sample| sample.accept.iter().cloned()));
            for sentence in sentences {
                assert!(
                    !sentence.contains(" + ") && !sentence.contains('/') && !sentence.contains('<') && !sentence.contains("  "),
                    "formula {} accepts a scaffold: {sentence:?}",
                    formula.id
                );
                assert!(sentence.ends_with(['.', '?', '!']), "formula {} accepts an unfinished {sentence:?}", formula.id);
                assert!(
                    sentence.starts_with(char::is_uppercase),
                    "formula {} accepts {sentence:?} in lower case",
                    formula.id
                );
                accepted += 1;
            }
        }
        assert!(accepted > 300, "the pack should accept the contractions it teaches, accepted {accepted}");
    }

    #[test]
    fn the_shipped_pack_is_a_tree_with_room_to_start() {
        // A formula with no parent opens on the first day; a pack where
        // nearly everything stands on something is a climb, not a list.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("packs/en-from-ru/pack.toml");
        let pack = Pack::read(&path).expect("the shipped pack should load");
        let roots: Vec<&str> = pack
            .formulas
            .iter()
            .filter(|formula| formula.parents.is_empty())
            .map(|formula| formula.id.as_str())
            .collect();
        assert!(roots.contains(&"be-present-statement"), "the first formula should stand on nothing: {roots:?}");
        assert!(
            roots.len() * 4 <= pack.formulas.len(),
            "most formulas should stand on another, but {} of {} are roots: {roots:?}",
            roots.len(),
            pack.formulas.len()
        );
        assert!(
            pack.formulas
                .iter()
                .filter(|formula| formula.slots.iter().any(|slot| slot.takes.is_some()))
                .count()
                >= 15,
            "the pack should let the learner's own words into the formulas that can take them"
        );
    }

    #[tokio::test]
    async fn a_word_dropped_from_a_pack_is_reported_not_deleted() {
        let pool = pool().await;
        load(&pool, &worded(1, "врач", "Он врач.")).await.unwrap();
        let mut shrunk = worded(2, "врач", "Он врач.");
        shrunk.words.retain(|word| word.lemma != "go");
        shrunk.formulas[0].samples[1].words.retain(|word| word != "go");
        load(&pool, &shrunk).await.unwrap();
        assert_eq!(orphaned_cards(&pool).await.unwrap(), vec!["en:go".to_string()]);
    }

    #[tokio::test]
    async fn a_word_the_learner_declared_is_theirs_not_an_orphan() {
        let pool = pool().await;
        load(&pool, &worded(1, "врач", "Он врач.")).await.unwrap();
        crate::inventory::answer(
            &pool,
            &[crate::inventory::Answer {
                word: "en:house".to_string(),
                known: true,
            }],
            Utc::now(),
        )
        .await
        .unwrap();
        assert_eq!(orphaned_cards(&pool).await.unwrap(), Vec::<String>::new());
    }
}
