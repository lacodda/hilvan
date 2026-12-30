---
title: Commands
description: Every command the hilvan binary has - the server, and the handful of jobs run beside it.
---

One binary does everything: it serves the tutor, and it runs the few jobs that are done by hand - hashing the password, loading a pack, moving the learner model in and out. Every command reads the same [environment](/hilvan/reference/configuration/), so the one that writes to the database writes to the database the server uses.

In a container the commands run inside it, next to the server:

```sh
docker compose exec -T server hilvan load-pack packs/en-from-ru/pack.toml
```

## `hilvan serve`

Runs the HTTP server: the API under `/api` and the tutor app everywhere else. It is what the container runs, and what `hilvan` with no command does too.

```sh
hilvan serve
```

On start it applies any pending migrations to the database, then binds `HILVAN_ADDR` (`0.0.0.0:8086` by default). A stand with no `HILVAN_PASSWORD_HASH` is open to anyone who can reach it, and the server says so in its log. The log goes to standard error; `RUST_LOG` filters it.

## `hilvan hash`

Hashes a password for `HILVAN_PASSWORD_HASH`, with Argon2id. Prompted for when it is not given, so it does not end up in the shell's history.

```sh
hilvan hash
```

The hash goes in the environment of the server, in single quotes in a `.env` file: it is full of `$`, which Docker Compose would otherwise read as variables.

## `hilvan load-pack <path>`

Loads a formula pack, or confirms it is already there. An unchanged pack is a no-op, and a changed one replaces its formulas without touching what the learner has learnt about them: the cards are kept by the formula's id. See [Packs](/hilvan/reference/packs/) for the format.

```sh
hilvan load-pack packs/en-from-ru/pack.toml
```

A migration updates the shape of the database, not the material in it: after an upgrade that changed the pack, load it again.

## `hilvan export`

Writes the learner model - everything the tutor knows about the learner - as one file, in the format the [learner model](/hilvan/reference/learner-model/) page publishes a schema for.

```sh
hilvan export --out hilvan-model.json
hilvan export --at 2026-03-01 --out march.json
```

| Option | Meaning |
| --- | --- |
| `-o`, `--out <file>` | Where to write it; standard output when left out. |
| `--at <moment>` | The model as it stood then instead of as it stands: a day (`YYYY-MM-DD`, its end, UTC) or an RFC 3339 date and time. |

## `hilvan import <file>`

Replaces the learner model with one `hilvan export` wrote. The model it replaces is written next to the database first, so an import is never the end of anything. The packs stay: load the ones the model was learnt on before importing it.

```sh
hilvan import hilvan-model.json
```

## `hilvan load-demo`

Loads a fictional learner, three weeks into English, onto a tutor that holds no learner: for a look around, for the screenshots in these docs, for a check of a new stand. It refuses a tutor that holds a learner already. Load the pack first.

```sh
hilvan load-demo
```

## `hilvan week`

Writes a week of study as a [note](/hilvan/reference/progress/#the-week-as-a-note): what was done, what was learnt, what came loose, where it leaves you. Markdown, so it goes wherever you keep notes, or into a letter.

```sh
hilvan week                                      # the last whole week, on the screen
hilvan week --of 2026-12-14                      # the week of that day
hilvan week --stand http://pi:8086 --out ~/notes # from a running tutor, as notes/hilvan-2026-W52.md
```

With `--stand` it signs in with the tutor's password - `HILVAN_PASSWORD` when set, asked for otherwise - so a task on your computer every Monday morning can leave the note where you will see it.

| Option | Meaning |
| --- | --- |
| `--of <day>` | Any day of the week to tell, `YYYY-MM-DD`. The last whole week by default; the week going on is told up to now. |
| `--out <path>` | A file, or a folder to write `hilvan-<year>-W<week>.md` into. Standard output by default. |
| `--stand <address>` | The tutor, as the app is opened: `http://pi:8086`. The database of this computer by default. |

## `hilvan compile`

Writes the [stories](/hilvan/reference/stories/) a stand is waiting for, with Claude Code on this computer: for a stand with no Claude API key, on your own Claude subscription. Run it where `claude` is installed and signed in - not on the stand.

```sh
hilvan compile --stand http://pi:8086
```

It signs in to the stand with the tutor's password - `HILVAN_PASSWORD` when set, asked for otherwise - takes each story waiting there, writes it with `claude -p` (no tools, no settings, no memory of the session: the request is all it is given), and hands the reply back. The stand checks every reply against the learner's words; a refused one comes back with the reasons and is written again, three times at most. It says what it is doing as it goes, and stops when nothing is waiting:

```
story 12: writing reply 1…
story 12: refused, written again: these words are neither the learner's nor the new ones: bakery (2)
story 12: writing reply 2…
story 12: ready, 9412 tokens
1 ready, 0 given up, 18730 tokens of your Claude subscription
```

| Option | Meaning |
| --- | --- |
| `--stand <address>` | The stand, as the app is opened: `http://pi:8086`, `https://hilvan.example`. |
| `--claude <command>` | Claude Code: the command, or the path to it. `claude` by default. |

A story taken and not handed back - the computer went to sleep, `claude` failed - is put back for the next run; one held longer than 15 minutes is taken again by whoever asks next.

## `hilvan prune-audio`

Drops sounds nobody has asked for in a while from the cache. Explicit rather than automatic: a paid sound dropped is a sound paid for again, and that is the learner's call, not a timer's. See [Voice](/hilvan/reference/voice/).

```sh
hilvan prune-audio --unused-days 90
```

| Option | Meaning |
| --- | --- |
| `--unused-days <days>` | Sounds unused for this many days go. 90 by default. |
