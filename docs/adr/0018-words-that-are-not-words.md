# 0018 · The inventory slips in words that are not words, and discounts what it says by them

Date: 2026-12-30. Status: accepted.

## Context

The inventory asks "do you know it?" of the commonest words of the language, and takes a yes at its word: the card is sewn, the level on Today counts it. A learner goes through a thousand words in an evening with a thumb, and some of the yeses are to words that only look familiar. Nothing in the answers tells which - the drill finds out a word at a time, over months - and until it does, everything counted from the inventory is counted too high by a part nobody knows. v0.15.0 is about to read a level off that count.

Testing knowledge by translation or by a choice of four would measure the word itself, and take ten seconds instead of one: five thousand words would never be asked. The tests of vocabulary size have had a cheap answer since Meara and Buxton (1987): among the real words, ask some that do not exist.

## Decision

**One made-up word for every fifteen real ones, in the run itself.** `lexicons/en/made-up.tsv` holds 333, each with the place it is asked at. It looks like any other word on the screen, transcription and voice included, and the app says it was none as soon as it is answered: a learner who was fooled learns that at once, and one who was not is not left wondering whether *strelve* is a word they should know.

**Made by rule, then read by eye.** A made-up word is a real one from the list begun with other sounds: *mystery*, *prystery*. It keeps the spelling and the stress of English, which random letters do not. It is refused when any source knows it - the English Speller Database at every size, WordNet, the pronouncing dictionary - when it sounds like a word that exists, and when it is a letter away from a spelling the learner may have met: "heator" would be answered yes by somebody who knows *heater*, and they would be right to. What the rules let through and a reader would not - rude, a brand, a word of another language - is struck out by hand in `tools/lexicon/made_up.py`.

**The correction is the standard one for guessing.** With *h* the share of real words said to be known and *f* the share of made-up ones, a learner who says yes to a word they do not hold as often as to one nobody can hold holds *(h - f) / (1 - f)* of the real words; the rest of the yeses, *f(1 - h) / (h(1 - f))* of them, are guesses. Finer models exist (Huibregtse, Admiraal and Meara 2002); they differ where *f* is large, and there the honest thing to say is that the answers cannot be read, which this one says too: at *f = h* every yes is a guess. Nothing is said before ten made-up words have been answered.

**It discounts counts, never cards.** Which of the yeses were guesses is not known, so no card is touched: each stays declared until a sentence asks it, as before. The share is taken off where a number is told - the estimated level, and beside the declared words on Today (`words.doubtful`).

**The answers are the learner's.** A made-up word's answer is a row of `inventory` with `made_up` set, has no card, is taken back like any other, and is in the learner model (format 7).

## Consequences

- An evening's thousand words are sixty-six longer: about two minutes.
- A learner who had gone through part of the inventory before v0.15.0 is not asked the made-up words of the part behind them: a dozen in a row that do not exist see themselves through, and would say nothing of the yeses given a month ago. Their share is measured on what is left of the run, and said once ten have been asked; one who had finished the run has no share, and nothing is taken off their counts.
- A new language needs its own list, or its counts go undiscounted.
- The list is part of what the share measures: changing it changes what past answers mean, so words are added to it, not swapped.
