---
title: Audio lessons
description: How a lesson is made from the queue, what it sounds like, the day's lesson and the week ahead, the stand-in voice, the podcast feed, the lesson endpoints, answers by ear, and what a lesson costs.
---

An audio lesson is the day's queue said aloud, the way Pimsleur's courses are: a question in the learner's own language, a pause to answer aloud in, the answer in a native voice, room to say it after them, and the phrase once more. Every phrase comes back inside the lesson at growing intervals. The learner takes the file on a walk and says how it went afterwards; what they heard moves the schedule like any answer. For how it is used, see [your first week](/hilvan/guides/your-first-week/#by-ear).

A lesson is for a day. The learner asks for one, or the day's is made as the day begins, or a week of them is made ahead for days away from the stand; a podcast app can fetch them all.

## What a lesson is made of

The phrases come from [`GET /api/today`](/hilvan/reference/api/#get-apitoday)'s queue in its own order - what is due, then what is new - and, for a lesson longer than the queue, from the cards that come back over the next seven days, the soonest first. On a break there is nothing to hear.

| Card | Heard as | Asks |
| --- | --- | --- |
| A formula, saying it | one of its worked examples, another each day | the meaning, then the phrase |
| A formula, understanding it | one of its worked examples | the phrase, then the meaning |
| A word | its anchor sentence with the sentence's translation; a word from a text, which has none, alone with its gloss | the phrase, then the meaning |
| A pair | not at all: choosing a word for a gap is done with the eyes | - |

A word with neither a translated sentence nor a gloss stays on its card. A lesson is in one pair of languages - the one the queue starts with.

## What it sounds like

One asking of a phrase:

1. the question - the meaning in the teacher's voice, or the phrase in the native one;
2. a pause to answer in: three seconds plus the length of the phrase, never less than four or more than six;
3. the answer;
4. room to say the phrase after the native voice: its length plus a second, from one and a half to six;
5. the phrase once more, in the native voice.

A phrase the learner has never met is **heard** before it is asked: a new formula's explanation, the meaning, the phrase slowly with room to repeat it, the phrase at speed with room again. It is then asked about 20 seconds, 2 minutes and 8 minutes on. A phrase already met is asked at once and again 5 minutes on. Between phrases there is a second and a half of silence.

A phrase comes into the lesson only if all of it - every time it will be heard - still fits the length; one that does not is left to the cards, and a later, shorter one may take its room. A recall that falls due is asked as soon as the phrase before it ends; when no new phrase is left to come in, the recall due soonest is asked early rather than leaving silence. The plan is one pure function in the core crate (`hilvan_core::lesson`), held by tests that a mutation of the intervals, the pauses or the length breaks.

## An echo lesson

The other kind of lesson asks nothing. Only the language being learnt is said: each phrase, room to say it after the voice, the phrase again and room again - a phrase never met starts slowly the first time. It comes back at the same intervals a recall lesson would ask it at. Nothing in it is graded, so it moves no card: it trains the mouth and the ear, not recall. Asked with `"kind": "echo"`; the day's lesson and the week ahead are recall lessons.

## How it is made

1. The phrases are planned on what the [audio cache](/hilvan/reference/voice/#the-audio-cache) already knows of their lines and a guess for the rest.
2. The lines the plan needs are priced: a line the cache does not have, in a language ElevenLabs speaks, costs what the plan charges for its characters. Phrases are paid for in the order the lesson takes them while the [budget](/hilvan/reference/voice/#the-elevenlabs-budget) lasts; the rest are said by the [stand-in voice](#the-stand-in-voice). A lesson that cannot be paid for and has nothing to stand in is not started, and says so with both numbers.
3. Each line is said through the cache - the learner's own language by Piper, the language being learnt by its voice - and decoded by ffmpeg to 16-bit mono at 24 kHz, cut to whole milliseconds.
4. The plan is made again on the real lengths, from the phrases the first one chose.
5. The silences are laid between the lines sample by sample, and ffmpeg encodes the whole once: MP3, 48 kbit/s mono, with an ID3 chapter for every time a phrase is heard or asked, titled by the phrase.

The file is kept in the database, like every sound the tutor makes, with its tags - title (`Mon 30 Nov · Answer aloud · 24 min`), artist `hilvan`, album `hilvan lessons`, genre `Speech` - so a player handed the file shelves it with the rest. Kept are the three latest lessons and the latest of each day from today on. A lesson that was being made, or waiting to be, when the server stopped is marked failed at the next start.

## The stand-in voice

When the paid voice cannot speak the language being learnt - the month's credits do not cover a phrase, or the account cannot be reached - Piper says it instead, if Piper has a voice for the language. A lesson takes the stand-in by whole phrases, never half a phrase in each voice, and counts them in `stand_in`; the app says so on the lesson. What the stand-in says is cached under its own engine: once the credits are back, the native voice takes its lines back. A card asked for while the paid voice fails is said by the stand-in too. And when even the tutor cannot be reached - the phone underground, a sound never kept - the app says the sentence in the phone's own voice.

## The day's lesson

As the tutor's day begins - just after midnight UTC, the day the schedule counts - and once shortly after the server starts, the stand makes the day's lesson: a recall lesson of the length the learner last chose, from that day's queue. It does so only while lessons are being taken: a lesson asked for, fetched or graded within the last seven days. A week without one and the mornings stop, so a stand nobody listens to spends neither the Pi's time nor the month's credits; asking for a lesson starts them again. A day that has a lesson already - asked for, made ahead, or tried that morning and failed - is not given another. `mornings` in `GET /api/lessons` says whether they are on.

## The week ahead

`POST /api/lessons/week` makes a recall lesson for each of the next seven days, today included, that has none - for days away from the stand. Each is made from the queue as it will stand on its day: the week is foreseen on a copy of the record, without the sounds, where every phrase of each day's lesson - and of the lessons those days already have, unless they were graded - is answered *held* through the same code a real answer takes, so the next day's queue is what the scheduler would make of it. The copy is thrown away; only the lessons are kept. A day with nothing to hear gets no lesson. What really happens on the road comes back when the phone is in reach again.

## The podcast feed

A podcast app does what a walk needs - fetches new episodes on its own, keeps them offline, plays with the screen locked, skips by chapter - so the stand publishes its lessons as an RSS feed. The feed's address carries a secret: a podcast app cannot sign in, and the address is the key. `POST /api/feed` makes one, retiring any before it, and answers `{ "feed": "/api/feed/{secret}" }`; `DELETE /api/feed` closes it.

| Address | What it answers |
| --- | --- |
| `GET /api/feed/{secret}` | The feed, `application/rss+xml`: every ready lesson an episode, the latest first, with `itunes:block` - no directory lists it. |
| `GET /api/feed/{secret}/lessons/{id}/audio.mp3` | The episode's file, by ranges as podcast apps ask for it (`206`, `Accept-Ranges: bytes`). |
| `GET /api/feed/{secret}/lessons/{id}/chapters.json` | Its chapters in the podcast namespace's JSON, a chapter for every time a phrase is heard or asked. The file carries them as ID3 chapters too. |

A wrong or retired secret answers `404`. The addresses inside the feed are built from how the app reached the stand (`Host`, or `X-Forwarded-Host` and `X-Forwarded-Proto` behind a proxy). What was heard in a podcast app is graded in the tutor - *Heard it elsewhere* on the lesson lists every phrase it asks, held unless marked slipped or not heard - because a podcast app does not say what came in the pause. ffmpeg is the one on the path, or `HILVAN_FFMPEG` ([configuration](/hilvan/reference/configuration/)); the image ships Debian's.

## `GET /api/lessons`

What the lesson screen opens on.

```json
{
  "minutes": 25,
  "lengths": [15, 25, 40],
  "mornings": true,
  "feed": "/api/feed/3f9c…",
  "lessons": [
    {
      "id": 3,
      "asked_at": "2026-11-21T18:02:11Z",
      "day": "2026-11-21",
      "kind": "recall",
      "origin": "asked",
      "minutes": 25,
      "state": "ready",
      "error": null,
      "done": 48,
      "total": 48,
      "built_at": "2026-11-21T18:03:40Z",
      "length_ms": 1476200,
      "credits": 412,
      "stand_in": 0,
      "graded_at": null,
      "phrases": [
        {
          "card": { "kind": "formula", "id": "be-present-statement", "direction": "produce" },
          "native": "<the meaning, in the learner's language>",
          "target": "I am at home.",
          "asks": "produce",
          "fresh": false
        }
      ],
      "chapters": [
        { "phrase": 0, "turn": "asked", "start_ms": 0, "end_ms": 11800 }
      ]
    }
  ]
}
```

`minutes` is the length the learner last asked for, 25 until they have. `mornings` says whether the day's lesson is being made each morning; `feed` is the podcast feed's path, secret and all, or `null`. `lessons` are the lessons kept, the latest day first and the latest made first within a day. A lesson's `day` is the tutor's day it is for; `kind` is `recall` or `echo`; `origin` is `asked`, `morning` or `ahead`. Its `state` is `waiting` (made ahead, its turn not come - a stand makes one lesson at a time), `building`, `ready` or `failed`; while it is `building`, `done` of `total` lines have been said; a failed one carries `error` in words the learner can act on. `credits` is what its new lines cost; `stand_in` is how many of its phrases the stand-in voice said; `graded_at` is when the first answer heard in it arrived, on whichever device. `phrases` are in the order first heard, and each chapter names its phrase by its place there; `turn` is `heard` for the first hearing of a fresh phrase and every stretch of an echo lesson, and `asked` for every asking. Both lists are empty until the lesson is ready.

## `POST /api/lessons`

Asks for a lesson for today, and keeps its length as the one the learner likes.

```json
{ "minutes": 25, "kind": "recall" }
```

`kind` is `recall` (the default) or `echo`.

**Response** `202` with the lesson as it starts, `state: "building"`; the app follows it with `GET /api/lessons/{id}`. A stand makes one lesson at a time: asking while one is being made answers with that one. **Response** `422` for a length other than 15, 25 or 40.

## `POST /api/lessons/week`

Asks for the [week ahead](#the-week-ahead): a recall lesson for each of the next seven days that has none, made one after another in the background.

```json
{ "minutes": 25 }
```

**Response** `202` with `{ "lessons": [...] }`, the lessons written down, `state: "waiting"`; an empty list when every day is covered. While lessons are being made, the list holds the one in the making. **Response** `422` for a length not offered.

## `GET /api/lessons/{id}`

One lesson, in the shape above. `404` when there is no such lesson.

## `GET /api/lessons/{id}/audio`

The lesson's file, `audio/mpeg`. It never changes once made: `Cache-Control` is `private, max-age=31536000, immutable`. The app downloads it whole and plays it from the device. With `?download=true` it is handed over as a file to save - into a phone's folder, onto a player - named by its day and kind (`hilvan-2026-11-21-recall.mp3`). A single byte range is answered `206`. `404` while the lesson is not ready, or once it has been let go.

## `POST /api/heard`

A phrase heard in a lesson, graded by the learner afterwards - held or slipped. It travels the device's line like every answer ([answers from the device](/hilvan/reference/api/#answers-from-the-device)), so a lesson graded in the park arrives at home.

```json
{
  "answer_id": "9b2e4f10-7c3a-4d55-a1e8-2f6b0c9d8e71",
  "answered_at": "2026-11-22T08:14:05.000Z",
  "card": { "kind": "formula", "id": "be-present-statement", "direction": "produce" },
  "rating": "good",
  "lesson": 3
}
```

| Field | Type | Required | Meaning |
| --- | --- | --- | --- |
| `card` | object | yes | The card the phrase answers: `{ "kind": "formula", "id", "direction" }` or `{ "kind": "word", "id" }`, as the lesson's phrase names it. |
| `rating` | string | yes | `again`, `hard`, `good` or `easy`. The app sends `good` for held and `again` for slipped. |
| `lesson` | integer | no | The lesson it was heard in: the lesson is graded once its first answer arrives. |

`answered_at` is when the phrase was heard, by the device's clock. The answer moves the card through FSRS as a graded card does, with no time and nothing typed, and the review is marked `heard` in the [learner model](/hilvan/reference/learner-model/). A word heard for the first time is anchored in the sentence the lesson said it in.

**Response** `200`: the same shape as a formula's review. **Response** `404` when the card is not there.
