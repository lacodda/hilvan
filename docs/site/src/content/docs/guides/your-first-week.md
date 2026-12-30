---
title: Your first week
description: Loading the pack, signing in, what a sitting looks like - at home, in a few minutes, on the road - what happens when you miss days or go away, and what to expect as new formulas turn into basted ones and basted ones into sewn.
---

This is what actually happens once the tutor has material in it: loading a pack, signing in, and the shape of a sitting from the first day through the first week.

## Loading the pack

The tutor starts empty - no formulas, nothing to review. Load one:

```sh
hilvan load-pack packs/en-from-ru/pack.toml
```

This is a one-time step (or one you repeat only when the pack file itself changes - see [Formula packs](/hilvan/reference/packs/)). Running it again does nothing new, so it is safe to leave in the container's startup if that is convenient.

## Signing in

If the stand has [`HILVAN_PASSWORD_HASH`](/hilvan/reference/configuration/#the-password) set, the app asks for the password once; the session then lasts 90 days and every visit pushes that out, so this is not a daily step - and it survives the stand being updated. On an open stand - no password set - there is nothing to sign into at all.

## What you already know

Before the first formula, the tutor can learn what you bring. **What you already know** on Today - **Word check** in its footer later - walks the commonest words of English one at a time and asks one thing of each: do you know it? Tap **I know it** if you would understand the word in a sentence, **No** if not; on a keyboard, right and left (or Y and N), and backspace takes the last answer back.

A word you know starts **sewn**, and the levels on Today count it at once. It is your word against the schedule, not a free pass: the first time a formula's sentence brings it, it is asked like any other word, and if it does not hold it comes loose. A word you do not know is never asked here again, and nothing about it changes. Neither answer counts among the day's answers, and neither takes a place from the day's new words.

A word's meaning is shown after you answer, never before: the question is whether you know the word, and a translation on the screen would answer it for you.

### Words that are not words

Every fifteen words or so, one goes by that is not a word: *strelve*, *glorld*, *prystery* - spelt and said as English is, and in no dictionary of it. The tutor says so as soon as you have answered. They are there because a thumb going through a thousand words says yes to some it only half knows, and nothing in a yes tells which. How often you "know" a word nobody can know is how often you say yes to a guess; once ten have gone by, the tutor says how many of your yeses are likely guesses, and counts [your level](/hilvan/reference/progress/) without them. The schedule is not touched: a word you guessed at comes loose the first time a sentence asks it.

The commonest thousand go by in an evening. The run goes on to the 5,000 level when you want it to; it is not something to finish before starting.

## A sitting

Open the app and it shows you today's queue: whatever is due for review, and - if the day has room - one new formula. That "one new formula a day" limit is deliberate. A formula is a shape you assemble until it stops needing thought, and starting two on the same day means neither gets that.

**Reviews always come before the new formula.** If three formulas are due, you work through those first; the new one, when there is room for it, comes last. A day where you start something new while forgetting yesterday's is the thing hilvan is built to avoid.

**Start**, at the foot of the screen, says about how long the whole queue takes. The buttons you press in a sitting - **Check**, **Next**, the grades - stay down there too, where a thumb reaches with the phone in one hand, however long the card above them is.

For each formula, you see the pattern, an explanation in your own language, and worked examples. The drill substitutes different words into the same shape, so you are producing the sentence, not just recognizing it - and you produce it by **typing** it.

Each turn, type the sentence and press **Check** (or **I don't know**, if nothing comes). The tutor says at once whether it is right, plays the sentence, and when it is not right, shows it with what did not come marked: a piece of the formula itself in one colour, a word the formula carries in another, and what you typed that it does not have struck through. Case and punctuation do not matter; spelling does. A contraction is as right as the full form - *I'm at home* and *I am at home* are one answer. Then **Say it and record** lets you hear yourself next to the voice.

After four turns the tutor grades the formula from what went wrong, not you:

- A slip of the shape - its own words, or their order - in half the turns or more: **again**, it comes back soon.
- One slip: **hard**.
- No slip: **good**. If every turn was right, you are asked one thing the tutor cannot see - whether it cost thought. **Easy** if it did not.

A word that did not come, when the shape did, is not held against the formula: the word goes back to your words, and comes back on its own card.

### Formulas that wait

Some formulas stand on others - *would like* on *want to*, the past of a question on the present one - and a formula opens only once the ones it stands on are sewn. When the next formula in the pack is still waiting, Today says so - "Next: *would like*, once *want to* is sewn" - and a formula that stands on nothing opens in its place.

### Your own words

**Your own words**, at the foot of Today, is where you add nouns and verbs from your own life: a verb in its plain form (*swim*), a noun as you would say it after *I have* (*a bicycle*), each with what it means. The drill puts them into the formulas that can take them - *can*, *must*, *will*, *want to* for verbs; *have got*, *would like* for nouns - in about half of their turns. A word hilvan does not know is kept, and marked in case it is a typo.

### The three forms

Above the prompt sits a switch: **Say it**, **Deny it**, **Ask it** - the statement, the negation and the question of the same shape. Tap one and you drill that form: what is on screen is what gets graded, always. The small bar under each tab says where that form stands, so an untouched question is visible next to a statement you have sewn.

The card the queue offered stays unanswered when you switch away from it, and comes round again - nothing is lost by wandering into the question for a minute.

They are three separate formulas with three separate schedules, because they are learnt separately: the negation with `don't` really is its own thing to remember. The switch is what stops them feeling like three unrelated cards.

### The ladder

Once you have revealed an answer, **Run the ladder** puts the same formula through every person at once - I, you, he, she, we, they - with everything else held still. Say them straight through without stopping. It takes about a minute, and it is how the choice between *am*, *is* and *are* stops being a decision you make each time.

### Both directions

From the second day on, some cards come the other way round: the English is the prompt, and what you produce is the meaning. Those you do not type: the sentence is played, you recall what it means, look, and grade yourself with four buttons - **Again** (nothing came), **Hard** (slowly, with effort), **Good** (it came), **Easy** (without thinking). They only decide when the card comes back. Understanding and saying are different skills - you will understand far more than you can say, which is normal - so each formula is scheduled twice, and the two never share a state. The Today screen shows the two columns side by side, **say** and **know**, and the gap between them is the honest picture.

A formula is only ever asked backwards after you have been shown it forwards, and the reverse card never uses up the day's one new formula.

### Words

After the formulas come the words. Every worked example of a formula carries a word or two - *home*, *doctor*, *ready* - and once you have drilled the formula, its words are yours to start: the next time Today is read, they wait after the formulas, the commonest first, at most ten new ones a day.

A new word is met before it is asked: the card says the word slowly, then the sentence you met it in, with the word marked, its transcription and its meaning. **Got it - ask me** takes the meaning away, plays the sentence again, and asks what the word means there. Show it, and grade it with the same four buttons.

The sentence it was first met in stays its sentence - you will hear the word in it every time it comes back. When the same word turns up in another formula's example, it is not a second card: the card lists that sentence under **Also met in**.

A word may be several words: *make a decision*, *turn off*. A phrase is one card like any other word, and its sentence marks it from its first word to its last - *Can you turn the light off?* marks *turn the light off*. If one of its words does not come when you type a sentence, it is the phrase's card that comes back.

On a word's card, and on the word sheet in the [reader](/hilvan/guides/reading/), the words of the same family are listed - *decide*, *decision*, *decisive* - each with its meaning and whether it is in your deck, basted or sewn. They are there to be noticed: each keeps its own card and its own schedule, and knowing one does not count as knowing the others.

Under **Your words** on Today, three bars show the levels - the commonest 1,000, 2,000 and 5,000 words of English - and how many of yours are sewn in each. They start near zero and fill slowly; they are measured against the language, not against the pack.

### How firmly it holds

Under the name of a card you have answered before runs a thin bar: how long it holds, on a scale of hours, days, weeks, months and a year, with a hairline where each begins. It is FSRS's stability - the time until you would recall it nine times out of ten - drawn rather than printed, and said in words underneath: "Holds for weeks". After you grade it the bar shows what the answer did: the stretch it grew by bright, or the stretch it lost as a warning.

### How long it took

Under the turn counter, a card that has been drilled a few times says how fast it usually comes - "usually 3.8s" - and after you grade it, whether this answer was quicker or slower than that. It is there to be noticed, nothing more: the schedule is not affected by how long you took. A formula that arrives after eight seconds of assembly is still on its way to being yours, and the number is how you watch that happen.

### A few minutes

When the queue is longer than five minutes, **Only a few minutes?** above **Start** offers a sitting of 5, 10 or 15. It takes cards from the front of the queue - reviews first, as always - for as long as they fit, measured by how long each card usually takes you, or cards of its kind when it has no pace of its own yet. Nothing further back is picked out because it is quick: what is owed first is done first. What is left waits for the next sitting, the same day or the next.

### Two words you mix up

When you type one word where the sentence has another - *tell* for *say* - the tutor notes it. Two words swapped twice, either way round, become a pair, and the pair comes in the queue as a card of its own. At most two new pairs open a day, and they take no room from new words.

![A pair of words you mix up: a sentence with the word left out, and the two to choose from](/hilvan/screenshots/pair.png)

The card shows the two words with what they mean, then up to four sentences you have met, each with one of the two left out. Choose the word that fits each. A sentence that holds both words, or neither, is never asked. The tutor checks the choices and grades the round as it grades a typed one: none wrong is good, one wrong is hard, half or more is again.

A pair waits for its sentences: one opened by swaps in substitutions only is asked in the sentences of those turns.

### One topic at a time

When the queue holds two or more cards about one topic - *Home*, *Food and drink*, *Time* - Today offers **One topic at a time** with a button for each. A sitting of one topic is the day's own cards about it, in the queue's order; a formula in it asks its sentences of that topic. Nothing new is added to the day: it is the same queue, cut by what it is about. The cards left out wait for the next sitting.

### From a keyboard

On a computer, the space bar does what the screen is waiting for - show the answer, next turn, grade it, next card - and **1** to **4** give the four grades: again, hard, good, easy. When a typed round was flawless, **3** is good and **4** is easy. The keys are read by their place on the keyboard, so they work on a Russian layout as on an English one; in the answer field they type, as they should.

## On the road

A sitting does not need the tutor in reach. Open the app from the home screen on a train, in the metro, on a plane, and it opens with today as it stood the last time it was read, says so at the top, and works: every turn is checked on the phone, by the same code the tutor grades with, and each answer is kept on the phone and sent - in the order you gave them - the next time the tutor can be reached. An answer given underground at nine is recorded at nine, wherever it arrives.

What it cannot say on the road is when a card comes back: that is the tutor's to work out, so after a grade the card says it is kept on the device. Today counts the answers still waiting, and the next time the app reaches the tutor they go, and the counts are the tutor's again.

For the road to work, the app has to have been opened once with the tutor in reach: that is when it keeps itself, today's cards and the sounds the sitting will play - every question and answer of today's queue, fetched in the background. The questions of a sitting are settled at that moment, so the sounds are the right ones. It also needs the tutor's `https://` address: a browser keeps nothing for a page served over plain `http://` (see [Running on a Raspberry Pi](/hilvan/guides/running-on-a-pi/#over-https)).

If you answer the same card on two devices before either reaches the tutor, both answers count, in the order you gave them.

## By ear

**By ear** on Today makes the same day into an audio lesson for a walk: 15, 25 or 40 minutes, chosen once and remembered. The tutor makes it in a minute or two - a new line takes a moment to say, one heard before is instant - and **Take it with you** downloads it whole to the phone, so it plays in the park as it does at home, with the screen locked and the phone's own buttons skipping by phrase.

![A lesson on the phone: how far into it, which phrase, back, pause and next](/hilvan/screenshots/lesson.png)

Each phrase is asked the way Pimsleur's courses ask: you hear the meaning, answer aloud in the pause, hear the answer, say it after the native voice, and hear it once more. A phrase you have never met is heard first, slowly and then at speed, and comes back several times as the lesson goes on; one you know comes back once. What is due comes first, then what is new, then - for a long lesson - what is about to be forgotten. Pairs stay on the cards.

At the end, or whenever you stop, **How did it go?** lists every phrase asked to the end: tap the ones that did not come, and the rest count as held. Those answers go to the schedule like any others - from the road too, at the moment you heard them - so a card heard on a walk is not asked again on the train.

**Say it after** is the other kind of lesson: only English, each phrase with room to say it after the voice, nothing asked and nothing to grade - for the mouth and the ear, on a day for that.

Once you take lessons, you need not ask: the day's lesson is made as the day begins, and is waiting when you open **By ear** - for as long as you keep taking them; a week without one and it waits for you to ask again. Going away? **Make the week ahead** makes a lesson for each of the next seven days, each from the day it is for, and **Take them with you** puts all seven on the phone.

A lesson can leave the app too. **Save the file** hands it over as an MP3 for a phone's folder or a player; **Share** sends it to another app. Or let a podcast app fetch them: **Make a podcast address** gives the address to subscribe to, and every lesson arrives as an episode, offline and with its chapters. Grade one heard there with **Heard it elsewhere**.

When the month's ElevenLabs credits run out, the phrases they cannot pay for are said by the stand-in voice, and the lesson says how many. More in [Audio lessons](/hilvan/reference/lessons/).

## On the home screen

Installed on a phone's home screen, the app has two shortcuts on its icon - press and hold it: **Today**, and **Ten minutes**, which opens straight into a sitting that fits ten minutes. The icon carries a number: the cards waiting to come back. Where the phone allows it - an installed app on Android - the number is recounted now and then while the app is closed, as cards come due, without the tutor having to reach the phone; elsewhere it is the number the app last left.

## This device

**This device**, in the footer of Today, holds what belongs to the phone or computer rather than to you: whether the app is dark, light or as the device is set (each device keeps its own), what is kept for the road and whether every answer has reached the tutor, and signing out. Signing out sends what is waiting first, and refuses while anything still has not reached the tutor - signing out forgets what the device keeps.

## Missed days

A day you miss leaves its cards waiting, and they are asked first when you come back. What they also do is take places from the new material: every card left over from before yesterday takes one of the day's ten new words, and once all ten are taken the new formula waits too. Today says so - "3 cards were left over from earlier days, so 7 new words open today instead of 10" - and the next formula's line says it is waiting for a day that begins with fewer left over.

The count is made as the day begins, so clearing the leftovers does not open another round of new material the same day: a day of catching up stays a day of catching up, and the next one starts fresh. A card that came due less than a day ago is never counted - it may have come due an hour after yesterday's sitting.

## A break

**Take a break**, in the footer of Today, stops the schedule's clock while you are away: a holiday, a busy fortnight. Give the day you will be back, or leave it empty and tap **I'm back** on Today when you are. While the break lasts Today asks for nothing, and when it ends everything picks up where it was - the same cards in the same order at the same pace - instead of a fortnight's reviews landing on the first evening home. An answer given during a break ends it.

Memory does not stop for a holiday, and the tutor does not pretend it does: the first answer after a break counts every day since the one before, so some cards come back loose. That is what the first days back are for.

If you were away without saying so - three days or more since your last answer, with cards waiting - Today offers to count it as a break: **Count it as a break** stops the clock from your last answer to now, what was owed is owed no longer, and the toast that confirms it has an **Undo**. A weekend is not offered: what came due over two days is a sitting's worth, and it should be done.

## What slipped

A card slips when you had it - you came up with it on an earlier day - and then could not: the formula that was sewn and would not come, the word met last week and gone, the word you said you knew in the inventory and did not. Learning something new in a sitting, failing it and getting it right ten minutes later is not slipping.

**What slipped**, in the footer of Today, lists this week's and last week's, each with where it stands now. On the first sitting of a week - until your first answer of it - a note comes up by itself with last week's: how many slipped and the first few by name. There is nothing to do about them; they come back sooner on their own. A formula that slips week after week is worth a second look at its explanation.

## New, basted, sewn

Every formula is in one of three states - the basting-stitch metaphor the product is named for:

- **New** - never answered.
- **Basted** - tacked in place: you have answered it, but the thread is still loose. It comes back soon, and a rough answer keeps it loose or a lapse can send it back here.
- **Sewn** - holding over long stretches of time. It still comes back, just rarely.

A formula moves from new to basted the first time you answer it, and from basted to sewn once it has held over long enough intervals. A forgotten formula that had been sewn goes back to basted, not to new - the stitch came loose, but you have not lost everything you knew about it.

## Then and now

**Then and now**, in the footer of Today, sets a day of your choosing beside today: formulas started, formulas you can say and understand, the words of each level, the answers given. Nothing is stored for it - the tutor plays your answers up to that evening through the schedule again - so any day since the first answer can be looked at. The same screen downloads your [learner model](/hilvan/reference/learner-model/) as a file, as it stands or as it stood that day.

## Your week as a note

`hilvan week` writes the week behind you as a page of Markdown: the days and minutes, the words and formulas that took hold, what came loose, about what level it all adds up to, and when the next thousand words comes at the pace you keep. Run it on a Monday, or have your computer run it and leave the note among your others: [`hilvan week`](/hilvan/reference/commands/#hilvan-week). How each number is worked out is told in [Progress](/hilvan/reference/progress/).

## What the first week looks like

Day one is one formula: the first shape in the pack, with no reviews yet because nothing has been introduced before it. Day two adds the second formula, plus a review of the first - now due back. By day four or five, most sittings are mostly review, with the day's one new formula near the end. This is normal: reviews accumulate faster than they clear in the first week, because everything you have learned is still loose.

By the end of the week you will have somewhere around seven formulas started, most still basted, a few possibly sewn if you answered them well and their intervals happened to fall due again already. Do not expect "sewn" to dominate this early - stability builds over weeks, not days. What to watch instead is whether a sitting stays short: five to ten cards a day is the target shape, not fifty.

Because each formula is asked both ways, a sitting has roughly twice the cards it would otherwise - but the reverse ones are quicker, since recognising is the easier half. Words add five or six cards on the day their formula is drilled, and the reviews of them after; a word card is the quickest card there is. If sittings start feeling long, that is worth saying out loud rather than pushing through: the pace is a product decision, and it can change.
