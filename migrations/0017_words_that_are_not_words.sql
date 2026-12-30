-- The inventory asks a made-up word now and then: "strelve - do you know
-- it?". What the learner says of those tells how far the rest of their "I
-- know it" can be trusted. A made-up word has no card and is declared
-- nothing; its answer is kept beside the others, marked, so that a word the
-- lexicon learns one day is never taken for one that was made up.
ALTER TABLE inventory ADD COLUMN made_up INTEGER NOT NULL DEFAULT 0 CHECK (made_up IN (0, 1));
