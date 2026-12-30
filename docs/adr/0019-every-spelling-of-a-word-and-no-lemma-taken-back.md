# 0019 · The lexicon reads every country's spelling, and keeps every lemma it has shipped

Date: 2026-12-30. Status: accepted. Amends [0006](0006-words-sentences-and-the-lexicon.md).

## Context

A page written to measure learners by held "so", and the lexicon could not read it. The commonest adverb of the language, the thirty-third word of English, was not among its ten thousand lemmas; nor were *online*, *casino*, *Muslim*, *embed*. *Color* had no *colored*, *employee* no *employees*, and a text that said *neighbour*, *grey* or *theatre* was counted as full of words past the lexicon. Coverage was told too low for every text, a story that said "so" was refused, and no card could be made of any of it.

The builder reads the English Speller Database, where a word spelt in several ways has a line for each spelling, marked by country and by how good a spelling it is there. It took the American first choice. Three things fell through: a word whose spellings are equals everywhere, marked with no country at all (*so* beside *sos*, the note); the forms of a lemma when they stood on a later line, after another spelling's; and every spelling that is right elsewhere.

## Decision

**A lemma is spelt the American way, and read in every way.** The transcription is American and the packs are written so; the British, Canadian and Australian spellings are among the lemma's forms. A text from London says *neighbour* and the learner's card for *neighbor* answers for it. Taken only where the word itself is common: past that the database's pairs are of words nobody reads.

**A spelling that is a word of its own stays one.** *Dialogue* is not the British for *dialog*, whatever a list of variants says. The few such are named in the builder.

**A lemma that has shipped is never taken back.** The ten thousand are a cut in a ranking, and mending the ranking moves words across it: 107 came in, and as many would have gone. A learner may hold a card on any of them, and a card on a lemma the lexicon does not have is an error where it is read. So the list is the first ten thousand and those shipped before that have fallen past them - 10,107 now - and the builder stops when a change would lose one.

**The made-up words are kept too.** Their list is made again from the lexicon, and a new list would ask other words and measure with another rule. A word stays unless it has become a word, or come within a letter of one: two of 333 did.

## Consequences

- Most of the commonest five thousand moved by a dozen places or two, a word with another spelling abroad - *theater*, *color*, *neighbor* - by hundreds, and 88 lemmas changed level. Today can tell a slightly different number after the update than before it, both ways.
- What was counted of a text is counted again when it is next opened: the count carries the fingerprint of the lexicon it was made with. The shelf was measured again for the release.
- The list grows past ten thousand a little at every mending. It costs a few hundred bytes.
