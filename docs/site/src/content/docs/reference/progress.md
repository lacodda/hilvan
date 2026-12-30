---
title: Progress
description: How the level, the forecast, the reference text and the week's note are worked out, and what each is worth - with the endpoints they are read from.
---

hilvan keeps no points and no streaks. It says how far you have come in four ways, each worked out from your answers at the moment it is asked for, and none of them stored: an old week read again says what it said.

## The reference text

A page that never changes, read against your words at the end of every month: 58 of its every 100 words were yours in September, 71 are in December. The words you hold grow on any list; this is what they are worth on a page.

The page is [`lexicons/en/reference.txt`](https://github.com/lacodda/hilvan/blob/main/lexicons/en/reference.txt): some six hundred and fifty words written for it, from the plainest sentences to a newspaper's, the same for every learner. It is counted as [any text of the reader](/hilvan/guides/reading/) is - a word is yours when its card is basted or sewn, names are left out - and no more is ever said than that: a text with 71 words of a hundred in hand is not 71 percent understood. A test holds the page to what it is; another page would be another curve.

## The level

An estimate in the letters of the Common European Framework, from two halves.

**Words.** How many of the commonest 5,000 lemmas you hold, against what James Milton and Thomaï Alexiou measured of learners of English at each level (2009, *Vocabulary size and the Common European Framework of Reference for Languages*):

| Level | Words of the 5,000, at least |
| --- | --- |
| A1 | 300 |
| A2 | 1,500 |
| B1 | 2,750 |
| B2 | 3,250 |
| C1 | 3,750 |
| C2 | 4,500 |

The study gives A1 no floor, only a ceiling; 300 is hilvan's own. A word declared known counts, less the part of them that are likely guesses by the [made-up words](/hilvan/guides/your-first-week/#words-that-are-not-words) of the word check. While the word check has words left to ask, the number is the least it can be, and is told so.

**Formulas.** A pack says the level of each of its [formulas](/hilvan/reference/packs/). A level is reached when four in five of its formulas, and of every level under it, are sewn on the side you say.

The level told is the lower of the two. A pack that ends at A2 cannot show more than A2 however many words you hold; the two halves are told apart so you can see which one is holding the other back. With a pack that gives its formulas no level, the words speak alone.

It is an estimate of what the tutor has seen. It has not heard you speak to anybody, and it is not a certificate.

## The forecast

The next round number of words - 500, 1,000, 2,000, 3,000, 5,000 - and the day you get there at the pace you really keep: the words in hand now against four weeks ago, leaving out the words you came with: those declared in the word check are in hand, but declaring them is not a pace, and neither is the tutor asking them in its turn. Days on a [break](/hilvan/guides/your-first-week/#a-break) are left out of the four weeks. Beside the date is the one that one more evening a week would make it.

There is no date, and the reason is told instead, before two weeks of study (`too-soon`), when nothing was asked for four weeks (`not-studying`), when no more words are in hand than four weeks ago (`standing-still`), and when it is over three years away (`too-far`).

## The week as a note

[`hilvan week`](/hilvan/reference/commands/#hilvan-week) writes the week - Monday to Sunday - as Markdown: days, answers and minutes, what was learnt, what came loose, and the three measures above against the week before. In the week a month ends, the month too. This is one of the [demo learner's](/hilvan/reference/learner-model/#the-demo-learner), shortened:

```md
# Week of 21 December 2026

**4 of 7 days**, 48 answers, 5 min; 3 days on a break.

| Mon | Tue | Wed | Thu | Fri | Sat | Sun |
| --- | --- | --- | --- | --- | --- | --- |
| 2 min | 1 min | off | off | off | 1 min | 2 min |

## Learnt

- **8 words** first asked: bridge (...), brother (...), honey (...), meat (...), mom (...), phone (...), tennis (...), weather (...)
- **6 words** sewn: bridge (...), brother (...), meat (...), phone (...), tennis (...), weather (...)
- **1 formula** begun: Present Simple, question
- **3 words** declared known in the word check

## Came loose

**1** did not come back when asked: rest (...)

## Where you stand

- Short of **A1** so far. Words: A1, 845 of the commonest 5000 at least - the word check has 3680 still to ask; A2 takes 655 more. Formulas: short of A1, sewn 13 of 18 at A1, 0 of 16 at A2.
- **1000 words around 13 March 2027**, at the pace of the last four weeks: 14 words and 6.6 days a week.
- **81 of every 100 words** of the reference text are yours, 80 a week ago.
```

Each word comes with its meaning in your own language, left out here.

An answer counts for three minutes at the most: a card left open while the kettle boils is not study. A lesson counts for its length once you have said how it went.

## Endpoints

All of them sit behind the [session](/hilvan/reference/api/#sessions).

### `GET /api/progress`

**Response** `200`:

```json
{
  "as_of": "2026-12-28T09:00:00Z",
  "estimate": {
    "level": "A1",
    "words": {
      "level": "A2",
      "held": 1512,
      "of": 5000,
      "guesses": 41,
      "unasked": 3104,
      "next": { "level": "B1", "words": 1238 }
    },
    "formulas": [
      { "level": "A1", "formulas": 18, "sewn": 17 },
      { "level": "A2", "formulas": 16, "sewn": 4 }
    ],
    "formulas_level": "A1"
  },
  "forecast": {
    "goal": 2000,
    "held": 1530,
    "per_week": 21.4,
    "days_a_week": 4.5,
    "on": "2027-06-01",
    "on_with_one_more_day": "2027-05-04",
    "why_not": null
  },
  "reference": [
    {
      "at": "2026-11-30T23:59:59.999Z",
      "coverage": { "words": 651, "sewn": 452, "basted": 4, "deck": 0, "unknown": 193, "beyond": 2, "names": 0 },
      "percent": 70
    }
  ]
}
```

`forecast` is `null` before the first answer and past the last goal; `forecast.held` counts every word in hand, `estimate.words.held` those of the commonest 5,000. `reference` holds the end of each month since the first answer, twelve at most, and now; it is empty for a language hilvan has no page of. Its `coverage` is counted as a text of the reader is, but `deck` is always 0: a word waiting unopened is counted `unknown`, the past does not tell the two apart.

### `GET /api/week`

`?of=` any day of the week asked for, `YYYY-MM-DD`; the last whole week when left out. A week still going on is told up to now, with `so_far: true`.

**Response** `200`: `starts_on`, `ends_on`, `so_far`; `days` - for each, `on`, `answers`, `ms` and `away`, whether it was on a break; `studied`, how many had an answer; `answers`, `ms`, `lessons_ms`; `changes`, as below, from the end of the week before; `slips`, as [`GET /api/drift`](/hilvan/reference/api/#get-apidrift) tells them; `forecast`; `month`, the changes of the month that ended in the week, or `null`. **Response** `422` for a week that has not begun.

### `GET /api/week/note`

The same week as the note above: `text/markdown`, named `hilvan-2026-W52.md`.

### `GET /api/model/changes`

What changed between two moments.

`?from=` and `?to=`, RFC 3339; now, and four weeks before it, when left out.

```json
{
  "from": "2026-11-30T23:59:59.999Z",
  "to": "2026-12-28T09:00:00Z",
  "words": {
    "started": [{ "id": "en:house", "name": "house", "gloss": "<what it means>" }],
    "sewn": [],
    "loosened": []
  },
  "formulas": { "started": [], "sewn": [], "loosened": [] },
  "declared": 0,
  "checked": [],
  "estimate": { "from": { "...": "as above" }, "to": { "...": "as above" } },
  "reference": { "from": { "...": "a point of the curve" }, "to": { "...": "a point of the curve" } }
}
```

`started` is what was asked for the first time in between, `sewn` what was sewn at the end and not at the beginning, `loosened` the reverse; formulas on the side that is said. A word declared known is neither: `declared` counts those declared in between and not asked yet, `checked` names those asked for the first time in between, whenever they were declared. **Response** `422` when `from` is after `to`.
