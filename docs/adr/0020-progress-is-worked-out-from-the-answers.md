# 0020 · How far the learner has come is worked out from their answers, and told in four measures

Date: 2026-12-30. Status: accepted.

## Context

hilvan could say what the learner holds now, and what they held on any day before. It could not answer the questions a learner in the third month asks: how far is that, how far will it be by summer, what did the last month do, and was the week worth the evenings. The usual answers are points, streaks and a percentage of a course. They measure use of the product, and this one has no course to be a percentage of.

Every answer is kept with its moment, so where any card stood at any moment can be worked out. That is one replay ([`src/history.rs`](../../src/history.rs)), and everything below reads it.

## Decision

**Nothing is stored.** A level, a curve, a week is a function of the answers and a moment. A week read a year later says what it said, a mended formula of the measure mends every past week with it, and a restored learner model has its whole past the moment it is loaded. Nothing has to be migrated, and no job has to run at midnight on a stand that may be asleep.

**A page that never changes.** [`lexicons/en/reference.txt`](../../lexicons/en/reference.txt) is read against the learner's words at the end of every month. Words held grow whatever they are; the share of one fixed page moves only when the words were worth having. The page is hilvan's own, written from the plainest sentences to a newspaper's so that a beginner and a reader both see it move, and a test holds it to its fingerprint: another page is another curve.

**A level is an estimate, and shows its halves.** Words against the bands Milton and Alexiou (2009) measured on the same five thousand; formulas by the level the pack's author gives each. The level told is the lower: words without grammar are not B1, nor the reverse. Averaging them would hide exactly what the learner can act on. Guesses found by the made-up words ([0018](0018-words-that-are-not-words.md)) are taken off first. A pack that ends at A2 cannot show more than A2, and says so: the tutor does not claim what it has not taught.

**A forecast is the pace kept, or no date and why.** The words in hand now against four weeks ago, breaks and the words the learner came with left out. Declared words are knowledge, not pace: an evening of the inventory would promise fluency by Easter, and so would the week the tutor gets round to asking them. When the answer would be a guess - two weeks of study, nothing asked, more lost than learnt, over three years - the reason is told instead of the date.

**The week is a note, not a letter.** `hilvan week` writes Markdown that goes into a folder, a vault, a pipe. A letter needs a mail account on the stand, its password, and a way to stop it; a file needs none of these, and whoever wants a letter has `hilvan week | mail`. The command asks a stand over the network as `hilvan compile` does, so the note can be made on the computer the vault is on.

## Consequences

- Every read replays every answer, and a year of study is tens of thousands of them. If a stand ever feels it, the replay is what to remember, not the measures.
- What the packs call things, and which slips have been mended since, are of today even in an old week.
- A formula without a level is in no level's count. The shipped pack gives every one of its 34 a level, and a test asks it to.
- There is no screen yet: the measures are the API's and the note's. The screens come later, once they are drawn.
- A language needs a reference page and bands of its own, or it has neither the curve nor the level of words.
