-- A lesson every day: the day each lesson is for, the kind it is, what made
-- it, the voice it was said in, and whether it was graded.
--
-- Lessons are now made without being asked - the day's lesson as the day
-- begins, a week of them ahead for a trip away from the stand - and a
-- podcast app can fetch them. So a lesson is for a day; it is a recall
-- lesson (a question, a pause to answer aloud, the answer) or an echo
-- lesson (the phrase and room to say it after, nothing graded); it was
-- asked for, made in the morning, or made ahead; some of its phrases may be
-- in the stand-in voice, when the paid one could not pay for them; and it
-- is graded once, on whichever device it was heard. A lesson made ahead
-- waits its turn to be made: a stand makes one at a time.
--
-- Rebuilt rather than altered: the new columns carry checks, and `day` has
-- no default a lesson could honestly be given.

CREATE TABLE lesson_new (
    id         INTEGER PRIMARY KEY,
    asked_at   TEXT NOT NULL,              -- RFC 3339, UTC: when it was asked for
    day        TEXT NOT NULL,              -- YYYY-MM-DD, the tutor's day (UTC) it is for
    kind       TEXT NOT NULL CHECK (kind IN ('recall', 'echo')),
    origin     TEXT NOT NULL CHECK (origin IN ('asked', 'morning', 'ahead')),
    minutes    INTEGER NOT NULL CHECK (minutes IN (15, 25, 40)),
    state      TEXT NOT NULL CHECK (state IN ('waiting', 'building', 'ready', 'failed')),
    error      TEXT,                       -- why a failed lesson failed, as the learner reads it
    done       INTEGER NOT NULL DEFAULT 0, -- lines spoken so far, while building
    total      INTEGER NOT NULL DEFAULT 0, -- lines it needs
    built_at   TEXT,                       -- RFC 3339, UTC: when it was ready
    length_ms  INTEGER,                    -- how long it lasts
    plan       TEXT,                       -- JSON: its phrases, with the cards they answer, and its chapters
    credits    INTEGER NOT NULL DEFAULT 0, -- what its new lines cost the paid voice
    stand_in   INTEGER NOT NULL DEFAULT 0, -- how many of its phrases the stand-in voice said
    graded_at  TEXT,                       -- RFC 3339, UTC: when the first answer heard in it arrived
    bytes      BLOB                        -- the file, audio/mpeg
) STRICT;

INSERT INTO lesson_new (id, asked_at, day, kind, origin, minutes, state, error, done, total, built_at, length_ms, plan, credits, bytes)
SELECT id, asked_at, substr(asked_at, 1, 10), 'recall', 'asked', minutes, state, error, done, total, built_at, length_ms, plan, credits, bytes
FROM lesson;

DROP TABLE lesson;
ALTER TABLE lesson_new RENAME TO lesson;

CREATE INDEX lesson_by_state ON lesson(state, id);
CREATE INDEX lesson_by_day ON lesson(day, id);
