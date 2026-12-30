# Changelog

All notable changes to this project are documented here. The file is
written by [git-cliff](https://git-cliff.org) from the commits since the
last release, which follow [Conventional Commits](https://www.conventionalcommits.org):

```console
$ git cliff --unreleased --tag vX.Y.Z --prepend CHANGELOG.md
```

## [0.15.0] - 2026-12-30

### Bug Fixes
- Read "so", and every country's spelling of a word
- Tell the likely guesses on Today, and why there is no budget

### Build
- Update the stack
- Take the components of dowel-ui 1.5
- Hold css-what and domutils past their advisories

### Documentation
- Describe the week as a note on the front page

### Features
- Slip in words that are not words
- Offer words a story can be about
- Name the permission an ElevenLabs key lacks
- Tell the week as a note

### Refactoring
- Split the reading of a run

## [0.14.0] - 2026-12-08

### Dependencies
- Update serde_json and pin-project-lite past their advisories

### Documentation
- Describe stories on the front page and in the status

### Features
- Write stories from the learner model with Claude
- Read, take or set aside a story written in your words

## [0.13.0] - 2026-11-30

### Bug Fixes
- Keep the reader's foot above a phone's home indicator
- Satisfy clippy pedantic in the lesson and feed code

### Dependencies
- Update the stack

### Documentation
- Explain the day's lesson, the week ahead, the feed and the stand-in

### Features
- Plan an echo lesson, said after the voice and never graded
- Let Piper stand in when the paid voice cannot speak
- Make lessons each morning and a week ahead, with a feed
- Take the week, echo lessons and the feed; let the phone speak

### Testing
- Assert lengths, not emptiness, as clippy 1.100 asks

## [0.12.0] - 2026-11-21

### Breaking Changes
- The learner model file is format 6
(learner-model-6.json): every review carries heard, and the file
carries lesson_minutes; format 5 is refused. GET /api/listen is
removed.

### Bug Fixes
- Hear only what was played, and say where the grades are
- Pass over processing instructions, which html5gum 0.9.2 reports

### Dependencies
- Update the stack

### Documentation
- Explain audio lessons, answers by ear and format 6

### Features
- Read on dowel's Reader block, on dowel-ui 1.0
- Plan an audio lesson the way Pimsleur's courses do
- Hear today's cards as an audio lesson

## [0.11.0] - 2026-11-12

### Breaking Changes
- The learner model file is format 5
(learner-model-5.json): cards of kind `pair`, phrases as words, and
`swapped` on every typed turn; format 4 is refused.

### CI
- Release from release.toml, with the Checked live list on the page

### Dependencies
- Take minimatch 11 past eslint's range in the app
- Update the stack, and take dowel-ui 0.43

### Documentation
- Explain phrases, families, pairs and topics, and format 5
- Say the status in fewer words

### Features
- Learn phrases and word families, pair confused words, sit by topic
- Teach collocations and phrasal verbs, split the continuous, add topics
- Ask pairs, sit by topic, show families, say sentences with the core
- Carry each word's meaning for after the answer
- A sitting of one topic asks its formulas' sentences of it

### Testing
- Catch a phrase's lost word, a sentence holding both of a pair, and a book's chapters
- Show the value when a list is expected empty, as clippy 1.99 asks
- Say why in a comment, as toBe takes one argument

## [0.10.0] - 2026-11-01

### Breaking Changes
- The learner model file is format 4, described by learner-model-4.json: a text carries its `chapters`, `author` and `source`; files of format 3 are refused. `GET /api/texts` answers `{ texts, next }` rather than a list. The text table is built again so its ids are never given twice. The demo learner is made again with a book opened from a file.

### Dependencies
- Update the toolchain and dependencies

### Documentation
- Explain books, the shelf and format 4, and bump to 0.10.0

### Features
- Read books in chapters, take texts by a link or from the shelf, and pick the next one
- Read a book by chapters, take from the shelf, and see what to read next

### Refactoring
- Tell the reader's place against the chapter it is in

## [0.9.0] - 2026-10-26

### Breaking Changes
- The learner model file is format 3, described by learner-model-3.json, and carries `texts` and `picks`; files of format 2 are refused. The pack is version 6, with a glossary of every lemma of the lexicon: load it again. The demo learner is made again with a text read and words taken from it.

### Documentation
- Explain reading, the glossary and format 3, and bump to 0.9.0

### Features
- Read any text as the learner's own and take its words into the deck
- Read a text, tap a word, take it into the deck, sweep the rest as known

## [0.8.0] - 2026-10-20

### Breaking Changes
- Every answer carries `answer_id` and `answered_at`, and is refused without them: it is taken once, at the moment its device gave it. `POST /api/formulas/{id}/check` is gone - the app checks each typed turn with the core built to WebAssembly.

### Dependencies
- Update the toolchain and dependencies

### Documentation
- Give every command a reference page, and say the status in one paragraph
- Explain the road, short sittings and this device, and bump to 0.8.0

### Features
- Take each answer once, at the moment its device gave it
- Drill out of the tutor's reach, in a few minutes, with one hand and from a keyboard

## [0.7.0] - 2026-10-15

### Breaking Changes
- The learner model file is format 2, described by learner-model-2.json, and carries `breaks`; files of format 1 are refused. The demo learner is made again with a long weekend away and an absence counted as a break.

### Documentation
- Explain breaks, leftovers and what slipped, and bump to 0.7.0

### Features
- Stop the clock for a break and let leftovers take new places
- Keep breaks in the learner model file, format 2
- Take breaks, see what slipped and how firmly a card holds

## [0.6.0] - 2026-10-12

### Dependencies
- Update the dependencies and move to pnpm 10.34.5

### Documentation
- Explain the inventory, the learner model file and the demo, and bump to 0.6.0

### Features
- Declare the words a learner knows in an inventory
- Keep the learner model in one file, and replay any past day
- Go through the commonest words, and set any day beside today

### Testing
- Hold a first no and a past card's replay to account

## [0.5.0] - 2026-10-08

### Documentation
- Explain parents, typed answers and own words, and bump to 0.5.0

### Features
- Stand formulas on parents, check typed answers and take own words
- Name each formula's parents and accept contractions
- Type a formula, see what slipped, and add words of your own

### Testing
- Drill the shipped pack by typing its first sentence

## [0.4.0] - 2026-10-01

### Bug Fixes
- Advise sleeping more, ask without a dangling slot, vary must

### Dependencies
- Update, and take Button and the type scale from dowel

### Documentation
- Explain words, the lexicon and the levels
- Say the tutor teaches words, and bump to 0.4.0

### Features
- Rank English words by how often they are met
- Learn words inside the sentences they are met in
- Ask a word in its sentence and show the levels on Today

## [0.3.1] - 2026-09-23

### Bug Fixes
- Gather each image's digests by a pattern the other image cannot match

## [0.3.0] - 2026-09-23

### Bug Fixes
- Give pip a timeout so a stalled download fails instead of hanging
- Speak a language nobody chose a voice for with the voice Piper puts first

### Dependencies
- Update the dependencies and take the accent from dowel

### Documentation
- Make the readme a shopfront
- Centre the badges and drop the duplicate heading
- Say the tutor speaks, and bump to 0.3.0

### Features
- Answer a substitution with a sentence, not the scaffold
- Speak the material with Piper and ElevenLabs behind one cache
- Run a Piper voice beside the tutor and publish its image
- Hear every sentence, listen without reading, and choose the voices

## [0.2.2] - 2026-09-03

### Bug Fixes
- Drill the form you switch to, and name the tabs honestly

## [0.2.1] - 2026-09-03

### Bug Fixes
- Wear the product mark and set the screens at a readable size

## [0.2.0] - 2026-09-03

### Documentation
- Describe forms, directions and pace, and bump to 0.2.0

### Features
- Schedule each formula in both directions and group its forms
- Put the three forms on one card and drill both directions

## [0.1.2] - 2026-09-03

### Features
- Add an install compose that pulls the published image

## [0.1.1] - 2026-09-03

### Bug Fixes
- Keep the password as a hash and sessions in the database

## [0.1.0] - 2026-09-03

### Dependencies
- Update the toolchain and dependencies

### Documentation
- Document the API, packs and a learner's first week

### Features
- Scaffold the hilvan server, SPA, docs and CI
- Add the brand assets and the product colour
- Add the learner model, formula packs and FSRS scheduling
- Serve today's queue, the drill and a door to put them behind
- Add the tutor app - today, the drill and signing in

