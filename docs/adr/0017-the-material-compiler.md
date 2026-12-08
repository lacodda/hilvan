# 0017 · Material is compiled by Claude from a slice of the learner model, checked here word by word, and written on the stand with a key or on the learner's computer without one

Date: 2026-12-08. Status: accepted.

## Context

v0.14.0 is the material compiler: texts written for the learner from what they hold, the first of them a mini-story after A. J. Hoge - known words, three new ones, questions on every fact. The tutor has had every piece of the learner model for a while (cards, `met`, the lexicon, coverage arithmetic in the core); what it lacks is a writer, and a writer is a language model. Each choice here has a cheap form a later version would undo.

**Who pays.** A Claude API key on the stand costs money per story, on an account the owner has to open and fund. The owner already pays for Claude Code. A tutor that only works with an API key is a tutor whose material waits on a purchase; one that only works through Claude Code needs the computer it runs on to be awake.

**Trusting the writer.** A model asked to keep to a word list strays: a word it finds natural, a past tense the lexicon reads as an unknown lemma, a name it did not mean as one. A story with a stray word is not "mostly right" for a learner at 400 words: it is a gloss they have to look up, which is the thing the story exists to spare them. Asking the model to check itself is asking the same writer twice.

**Prompts as code.** A prompt edited in place changes what every later story is, and an old story can no longer say what it was made from. A prompt in the database is a prompt nobody reviews.

**Money.** An API reply has a price that depends on the model that answered, and the API can answer with another model than the one asked (server-side fallback). Claude Code reports a dollar figure for each run, which is what the call would have cost on the API - not what a subscription pays.

## Decision

**A writer is a trait with two implementations.** `compile::provider::Provider` takes a request - model, system prompt, prompt, JSON schema - and gives a reply: the output, the model that wrote it, its tokens, and its cost when it has one. `claude::Api` calls the Messages API over plain HTTP (there is no official Rust SDK): structured output by the schema, medium effort, `fallbacks: "default"` so an overloaded model is answered by another rather than failing, and the reply priced from a table of the model that actually answered. `desk::ClaudeCode` runs `claude -p` with `--json-schema` and nothing else it could reach - no tools, no settings, no MCP, no saved session - and reads `structured_output`. A future writer (another vendor, a local model) is a third implementation, not a change to the compiler.

**The stand chooses; the learner's computer comes to it.** With `HILVAN_ANTHROPIC_KEY` the stand writes as soon as a story is asked for, in the background. Without one - or when the learner chooses so in a setting - the request waits on the stand, and `hilvan compile --stand <address>` on a computer with Claude Code signs in with the tutor's password, takes each waiting request (`POST /api/desk/take`, held 15 minutes), writes it, and hands the reply back (`POST /api/desk/{id}`). The stand pulls nothing and opens nothing: the desk is an ordinary signed-in client. Both writers' replies enter by one function, `compile::give`.

**The check is the tutor's, on the reader's own analysis.** Every running word of the reply goes through `reading::analyse` and `hilvan_core::cover::standing`, the same path the reader's coverage takes: a word in hand is held as sewn, a new word as deck, and whatever stands `unknown` or `beyond` is a stray. What is analysed is exactly the text a taken story becomes - the story, then each question with its answer - and the title on its own: the reader tells a name by where it stands in the whole text ("Tom" opening every sentence is a rare word, "Is Tom tired?" makes it a name), so a check that read the questions and the reader that did not would disagree about the same word. The shape is checked too: exactly three new words from the candidates, each said twice, 10-18 sentences, 6-10 questions, formulas the learner has begun. A refused reply is asked again with the reasons and the previous reply appended (the retry prompt is part of the template); after three refusals the request fails, saying why. The slice is stored with the request, so a reply is checked against what its writer was shown, and a story can be compiled again from the same slice.

**Prompts are versioned files.** `prompts/<template>/<version>.toml`, embedded at compile time; a test fails when a file is not registered, and another holds every released version to its SHA-256 (line endings normalised), so a released prompt is never edited - the change is `2.toml`. A material keeps its template's name and version, every reply keeps the model it came from.

**Money is integer micro-dollars, per reply.** Each reply is a row of `compilation`: provider, model, tokens by kind (input, output, cache write, cache read), `cost_micros` and the reason it was refused. A desk reply's cost is `NULL` whatever Claude Code estimated: a subscription's tokens are tokens, not dollars. A story's cost is the sum of its replies, refused ones included; `GET /api/health` sums the calendar month.

**A story taken is a text and three picks.** Accepting adds the story to the reader as a plain text - its paragraphs, then the questions with their answers - and picks each new word at its first occurrence there, through `words::pick` - the same way a word tapped in the reader enters the deck: met, waiting to open, with its sentence. The story's formulas are not touched: a story is built only on formulas already begun, and opening new ones stays the queue's decision.

## Consequences

- A stand without a key and without a computer awake writes nothing; the Stories screen says what to run, and the story waits.
- The check is only as good as the lexicon: a word the lexicon does not know is refused even when it is ordinary, and the writer is told to say it otherwise. A word the lexicon lemmatises wrongly can pass. Both are the reader's limits too, and are fixed there for both.
- The prompts are in English and the material in the language being learnt; the learner's own language appears only in the meanings of the new words. A pack for another pair needs no new template.
- `material` and `compilation` are the stand's, not the learner's: the learner model's format does not change. A taken story lives on as a text and as picks, which are in it.
- Pricing is a table in the binary: a new model is unpriced (its tokens counted, `unpriced` set) until a release adds it.
