---
title: Stories
description: How a story is written from the learner model, checked word by word, written again when it strays, priced, and taken into the reader - the writers, the templates, hilvan compile, and the endpoints.
---

A story is material compiled from what the learner already has: a short story in the words they hold, built on the formulas they have begun, with exactly three new words said at least twice each, and a run of questions on every fact of it - A. J. Hoge's mini-stories, written for one learner. Claude writes it; the tutor checks every word of it against the learner's before the learner sees it. Taken, it is a text of the [reader](/hilvan/guides/reading/), and its new words are in the deck.

## What the writer is given

When a story is asked for, the tutor takes a **slice** of the learner model and keeps it with the request:

- **the words in hand** - every word card basted or sewn, the commonest first;
- **the formulas begun** - every formula whose card has left `new`, each with its first worked example;
- **twenty candidates for something new** - the words already in the deck and met in a sentence first, then the commonest words of the language that have no card, each with its gloss from the pack when there is one. A story is offered words it can be about: not the words of grammar - *whether*, *at*, *so* - which formulas and cards teach, and not a word one of the latest ten stories brought;
- **the titles of the latest ten stories**, so a story asked for again from the same deck is about something else.

The story is checked against the slice it was written from, not against a deck that moved while it was being written. A learner with fewer than 60 words in hand is told so, and nothing is asked: no honest story fits in fewer.

## The template

The prompt is a file in the repository: `prompts/story/1.toml` holds the system prompt, the prompt with the slice's placeholders, and the prompt that asks again after a refusal. A released version is never edited - a change is the next file, `2.toml` - so a story that says it was made with `story` v1 was made with exactly those words. A test holds every released file to its fingerprint. A story is asked with the newest version; the version is kept with it.

The writer answers in a fixed JSON shape - the title, the paragraphs, the three new words with their meaning in the learner's language, the questions with their answers, and the formulas used - enforced by the model's structured output.

## The check

Every running word of the reply is read the way the reader reads a text: lemmatised, names told apart, phrasal verbs found. What is read is exactly the text the reader will keep - the story, then each question with its answer - and the title apart from it, as the reader shows it as a heading. A capitalised word the lexicon has as a rare word is a name only where that text shows it to be one: asked about inside a question, "Is Violet happy?", it is; opening every sentence it stands in, it is not. A reply is **refused** when:

- a word is neither in hand, nor one of its new words, nor a name - the refusal names each such word and how often it came;
- it does not bring exactly three new words, or one of them is not a candidate, is given twice, or has no meaning;
- a new word is said fewer than twice in the story;
- the story is not 10 to 18 sentences, or there are not 6 to 10 questions, or the title is missing or longer than 80 characters;
- it names a formula the learner has not begun.

A refused reply is written again, with the previous reply and the reasons appended to the prompt: *"these words are neither the learner's nor the new ones: bakery (2), suddenly (1). Say those things with the words on the list"*. After the third refusal the story is **given up**, saying why. Every reply is kept with what it cost and why it was refused.

## Who writes

| Writer | Where | Paid by | Set up |
| --- | --- | --- | --- |
| `api` | on the stand, as soon as a story is asked for | the Claude API key on the stand | `HILVAN_ANTHROPIC_KEY` in `.env` ([configuration](/hilvan/reference/configuration/#the-writer-of-stories)) |
| `desk` | on the learner's computer, when [`hilvan compile`](/hilvan/reference/commands/#hilvan-compile) runs | the Claude subscription Claude Code is signed in with | nothing on the stand |

Without a key the stand's writer is the desk; with one, it is the API unless the learner chooses the desk on the Stories screen. The model asked for is `claude-opus-5-5`, at medium effort; the model each reply actually came from is kept with it. A server restarted while a story was being written puts it back to wait, and the API takes it up again.

## What a story costs

Every reply - the refused ones too - counts its tokens: input, output, and the prompt cache's writes and reads. A reply the API wrote is priced from the model it came from, kept in millionths of a dollar, and summed on the story: *"5,412 tokens · $0.052"*. A reply written on the desk counts its tokens and no money - the subscription paid for it - and says so: *"5,412 tokens on your Claude subscription"*. [`GET /api/health`](/hilvan/reference/health/#the-writer-of-stories) sums the calendar month.

## Taking a story

A story ready to read is shown with its new words marked, their meanings, its questions with the answers hidden, and what it cost. **Take it**, and the story becomes a text of the reader - its title, its paragraphs, and then each question with its answer as a paragraph of its own - and each new word is put in the deck from its first sentence in the story, exactly as a word tapped in the reader is: met in a sentence, waiting to open. **Set it aside**, and it leaves the list. A story taken stays a text; removing it is done from the texts.

## Endpoints

All sit behind the session, like the study endpoints.

### `GET /api/materials`

The writer and the latest 30 stories, newest first; those set aside are left out.

```json
{
  "compiler": { "provider": "desk", "api": false, "model": "claude-opus-5-5" },
  "materials": [
    {
      "id": 12,
      "template": "story",
      "version": 1,
      "state": "ready",
      "asked_at": "2026-12-08T10:02:11Z",
      "built_at": "2026-12-08T10:04:40Z",
      "title": "The Key in the Cake",
      "new_words": ["key", "lose", "cake"],
      "error": null,
      "attempts": 2,
      "cost": { "tokens": { "input": 7012, "output": 4100, "cache_write": 0, "cache_read": 0 }, "micros": 0, "subscription": true, "unpriced": false },
      "text_id": null
    }
  ]
}
```

`state` is `waiting` (asked for, or refused and waiting to be written again), `compiling` (in a writer's hands), `ready`, `failed`, `accepted` or `dismissed`. `attempts` counts the replies written. `cost.unpriced` is `true` when a reply came from a model without a known price, whose money is not in `micros`.

### `POST /api/materials`

Asks for a story: `{"template": "story"}`, or `{}` for the same. Answers `202` with the material, `waiting` - the stand's API starts writing it at once; the desk takes it on its next run. While a story is waiting or being written, asking again answers that one. `409` for a learner with too few words in hand and when no pack is loaded; `422` for a template the tutor does not have.

### `GET /api/materials/{id}`

One story whole: the summary above, and

```json
{
  "story": {
    "title": "The Key in the Cake",
    "paragraphs": [[{ "text": "Tom has a key.", "marks": [{ "start": 10, "length": 3, "word": 0 }] }]],
    "new_words": [{ "word": "key", "meaning": "ключ", "gloss": "ключ" }],
    "questions": [{ "question": "What does Tom have?", "answer": "A key." }],
    "formulas": ["To be"]
  },
  "model": "claude-opus-5-5",
  "provider": "desk",
  "refused": ["these words are neither the learner's nor the new ones: bakery (2). Say those things with the words on the list"],
  "known": 412
}
```

`paragraphs` are sentences as the reader cuts them; each mark is a new word, by character, with its index in `new_words`. `story` is `null` until the story is ready. `refused` holds the reasons of each refused reply, in order. `known` is how many words were in hand when it was asked for.

### `POST /api/materials/{id}/accept`

Takes a ready story: `{"text_id": 31, "picked": ["en:key", "en:lose", "en:cake"]}`. `409` for a story that is not ready.

### `DELETE /api/materials/{id}`

Sets a story aside: `204`. A story in the making stops waiting; `409` for one already taken.

### `PUT /api/compiler`

Chooses the writer: `{"provider": "api"}` or `{"provider": "desk"}`, answered with the writer as `GET /api/materials` gives it. `409` for the API on a stand without a key. Choosing the API sets it to every story waiting.

### The desk

What `hilvan compile` writes through; any client signed in can do the same.

- **`POST /api/desk/take`** - the oldest story waiting, or one held more than 15 minutes, now held for this caller: `{"id": 12, "attempt": 1, "template": "story", "request": {"model": "claude-opus-5-5", "system": "…", "prompt": "…", "schema": {…}}}`. `204` when nothing waits; `409` while the stand writes with the API.
- **`POST /api/desk/{id}`** - the reply: `{"attempt": 1, "reply": {"output": {…}, "model": "claude-opus-5-5", "usage": {"input": 3, "output": 2100, "cache_write": 4900, "cache_read": 0}}}`, answered `{"state": "ready", "reasons": []}`, or `waiting` with the reasons it was refused, or `failed`. `409` for a reply written for an attempt that is not the next one, or to a story no longer waiting for one.
- **`POST /api/desk/{id}/release`** - puts a held story back to wait: `204`.
