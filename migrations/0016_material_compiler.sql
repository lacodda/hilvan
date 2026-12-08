-- The material compiler: stories written from what the learner knows.
--
-- A language model is a compiler here, not a conversation: it is handed a
-- slice of the learner model - the words in hand, the formulas begun, the
-- candidates for something new - and a versioned template, and it writes
-- material of one shape. What it writes is checked against the slice before
-- the learner sees it; a reply that strays is refused and written again.
--
-- A request for material and the material are one row: it waits for a
-- writer, is being written, is ready (or failed), and is then accepted or
-- set aside. Every reply the writer gave is kept beside it with what it
-- cost, the refused ones too: they were paid for.

CREATE TABLE material (
    id          INTEGER PRIMARY KEY,
    template    TEXT NOT NULL,      -- 'story'
    version     INTEGER NOT NULL,   -- of the template, as prompts/ in the repository numbers it
    asked_at    TEXT NOT NULL,      -- RFC 3339, UTC
    state       TEXT NOT NULL CHECK (state IN ('waiting', 'compiling', 'ready', 'failed', 'accepted', 'dismissed')),
    claimed_at  TEXT,               -- RFC 3339, UTC: when a writer took it, while it is being written
    slice       TEXT NOT NULL,      -- JSON: the learner model as the writer was shown it
    body        TEXT,               -- JSON: the material, once a reply passed the check
    error       TEXT,               -- why a failed request failed, as the learner reads it
    built_at    TEXT,               -- RFC 3339, UTC: when it was ready
    decided_at  TEXT,               -- RFC 3339, UTC: when it was accepted or set aside
    text_id     INTEGER REFERENCES text(id) ON DELETE SET NULL   -- the text an accepted story became
) STRICT;

CREATE INDEX material_by_state ON material(state, id);

-- One reply of a writer to a request, in the order they came.
CREATE TABLE compilation (
    id                 INTEGER PRIMARY KEY,
    material_id        INTEGER NOT NULL REFERENCES material(id) ON DELETE CASCADE,
    position           INTEGER NOT NULL,   -- the attempt, from 0
    provider           TEXT NOT NULL CHECK (provider IN ('api', 'desk')),
    model              TEXT NOT NULL,      -- the model that wrote it: claude-opus-5-5
    at                 TEXT NOT NULL,      -- RFC 3339, UTC
    input_tokens       INTEGER NOT NULL,
    output_tokens      INTEGER NOT NULL,
    cache_write_tokens INTEGER NOT NULL DEFAULT 0,
    cache_read_tokens  INTEGER NOT NULL DEFAULT 0,
    cost_micros        INTEGER,            -- millionths of a dollar; NULL when a subscription paid for it
    reply              TEXT NOT NULL,      -- what came back, JSON, as it came
    refused            TEXT,               -- why the check refused it; NULL for the reply kept
    UNIQUE (material_id, position)
) STRICT;

CREATE INDEX compilation_by_moment ON compilation(at);
