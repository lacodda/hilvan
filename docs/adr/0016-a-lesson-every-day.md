# 0016 · A lesson is for a day: made each morning, foreseen a week ahead on a copy, fetched by a podcast app, and said by a stand-in when the paid voice cannot

Date: 2026-11-30. Status: accepted.

## Context

v0.12.0 made a lesson when the learner asked for one, kept the three latest, and played the newest from the phone (ADR 0015). v0.13.0 is about hearing one every day without asking: the day's lesson ready in the morning, a week of them for days away from the stand, a podcast app instead of the browser, a lesson of only the language being learnt, a file to copy to a player, and a voice that does not go silent when the month's credits run out. Each has a cheap form a later version would undo.

**A week made ahead.** Thursday's lesson made on Monday should be Thursday's: what will be due then, and not what Monday's lesson already asked. A second model of the coming days - due dates moved by hand, new material guessed - would be a second copy of the queue's rules, and drift from the first.

**The morning.** A cron job on the host is one line on a Pi, and then the product is a container plus an instruction to edit the host. A switch in the settings asks the learner a question the tutor can answer: whether lessons are being taken.

**The podcast app.** It cannot sign in. Opening the lesson files to the network, or a session that never expires, is a hole the size of the learner's study.

**The stand-in.** Refusing a lesson the credits cannot pay for (ADR 0015) leaves a learner without a key, or at the end of a month, with nothing to hear. Mixing voices inside one phrase is worse than one plainer voice.

## Decision

**A lesson is for a day, of a kind, made by something.** `lesson` gains `day` (the tutor's day, UTC, as the schedule counts), `kind` (`recall` or `echo`), `origin` (`asked`, `morning`, `ahead`), `stand_in` (phrases the stand-in said) and `graded_at`; the state `waiting` is a lesson made ahead whose turn has not come. The table is rebuilt (migration 0015): the new columns carry checks, and `day` has no honest default. Kept are the three latest lessons and the latest of each day from today on.

**An echo lesson is a kind of plan in the core.** `lesson::plan` takes a `Kind`: an echo stretch is the phrase, room to say it after, the phrase again, room again - slowly first for a phrase never met - at the recall lesson's intervals. Only the language being learnt is said, nothing is asked, and its chapters are all `heard`: it is not graded and moves no card.

**The week is foreseen on a copy of the record.** Every table but the sounds, the lessons and the sessions is copied into a file of its own (the stand's connection attaches it by a URI with `mode=rw`; a plain name would open in memory on an in-memory database). On the copy, each day's lesson is chosen from the queue as it stands that day, and each of its phrases - and those of lessons the day already has, unless graded - is answered `good` through `study::review_heard`, the road a real answer takes. The queue, the room for new material and FSRS are the real ones; the copy is dropped, the lessons are made from the phrases chosen, one at a time.

**The morning is the server's.** As the tutor's day begins, and once after the server starts, it makes the day's recall lesson of the chosen length - while a lesson was asked for, fetched or graded in the last seven days (`lesson.taken_at` in `settings`). A day with any lesson, failed included, gets no second one.

**The feed's address is its key.** `POST /api/feed` keeps a 256-bit secret in `settings`, retiring any before it; `/api/feed/{secret}`, its `…/lessons/{id}/audio.mp3` and `…/chapters.json` answer without a session, compare the secret in constant time, and answer `404` to anything else. The feed is RSS 2.0 with `itunes:block` and `podcast:locked`; the file is served by byte ranges, as podcast apps and Safari require; chapters are the file's ID3 frames and the podcast namespace's JSON. Grading stays in the tutor: *Heard it elsewhere* lists every phrase asked - held, slipped or not heard - and each answer names its lesson, which is then graded on every device.

**The stand-in is Piper, by whole phrases.** A lesson prices its phrases in the order it takes them while the month lasts; the rest have their lines in the language being learnt said by Piper's voice for it, when there is one, and are counted in `stand_in`. When the paid voice cannot be reached and Piper speaks in its place, every phrase counts. A lesson is refused only when it cannot be paid for and nothing can stand in. `Voices::line` falls back to the stand-in when the paid voice fails, so a card is not silent either; what the stand-in says is cached under Piper's key, and the native voice takes its lines back once it can. The app's last stand-in is the phone's own speech synthesis, for a sentence the tutor cannot give at all.

**A lesson is a file to keep.** `?download=true` hands it over as `hilvan-{day}-{kind}.mp3`, tagged with an album and a genre; the app also offers the platform's share sheet.

## Consequences

- A week made ahead is a guess that every phrase was held. The ones that slipped come back as answers when the phone is in reach, and the next lesson made at home is made from the truth.
- The day turns at midnight UTC, as the schedule's does: the morning lesson is ready from 21:00 the evening before at UTC-3, and from 10:00 at UTC+10. When the day boundary becomes a setting (v0.21.0), the morning moves with it.
- A stand that nobody takes lessons from stops making them within a week; a stand whose podcast app fetches every morning keeps making them, since a fetch is a lesson taken.
- Anyone holding the feed's address hears the lessons; a new address retires it.
- The learner model's format does not change: the lesson rows are the stand's, not the learner's.
