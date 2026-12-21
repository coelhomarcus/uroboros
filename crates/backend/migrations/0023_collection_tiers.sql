-- The tier a game has in a collection, which makes it a tier list. NULL when the user did not rank
-- it, as every game put in a collection before.
ALTER TABLE collection_games ADD COLUMN tier TEXT CHECK (tier IN ('s', 'a', 'b', 'c', 'd'));
