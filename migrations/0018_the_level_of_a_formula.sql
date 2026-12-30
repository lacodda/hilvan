-- The CEFR level a formula belongs to, as its pack's author places it: "A1"
-- to "C2". What the grammar half of the estimated level is counted from.
-- Null for a formula whose pack does not say; it is counted at no level.
ALTER TABLE formula ADD COLUMN level TEXT CHECK (level IN ('A1', 'A2', 'B1', 'B2', 'C1', 'C2'));
