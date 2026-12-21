-- How far a playthrough went: the story, the story and some of the rest, or all of it. NULL when the
-- user did not say, as for every playthrough recorded before.
ALTER TABLE finished_entries ADD COLUMN completion TEXT CHECK (completion IN ('story', 'extras', 'full'));
