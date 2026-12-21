-- How the user has a game: physical, digital, on a subscription or borrowed. NULL when they did not
-- say, as for every game added before.
ALTER TABLE games ADD COLUMN medium TEXT CHECK (medium IN ('physical', 'digital', 'subscription', 'borrowed'));
