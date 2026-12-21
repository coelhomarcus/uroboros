-- The anime of the catalogue, one row for each season or film as AniList counts them. Added by hand:
-- no account is ever read. AniList is only where what describes one is looked up.
CREATE TABLE anime (
    id             INTEGER   PRIMARY KEY,
    title          TEXT      NOT NULL CHECK (trim(title) <> ''),
    title_romaji   TEXT,
    title_native   TEXT,
    -- NULL means "in the catalogue, nowhere in particular". There is no watched status: see
    -- anime_watches.
    status         TEXT      CHECK (status IN ('watching', 'planning', 'paused', 'dropped')),
    format         TEXT      CHECK (format IN ('tv', 'tv_short', 'movie', 'special', 'ova', 'ona', 'music')),
    -- How many there are. NULL while AniList does not know, as for one still airing.
    episodes       INTEGER   CHECK (episodes > 0),
    -- How many the user watched this time, counted by hand.
    progress       INTEGER   NOT NULL DEFAULT 0 CHECK (progress >= 0),
    started_on     DATE,
    notes          TEXT      NOT NULL DEFAULT '',
    cover_url      TEXT,
    cover_explicit BOOLEAN   NOT NULL DEFAULT FALSE,
    banner_url     TEXT,
    summary        TEXT,
    season         TEXT      CHECK (season IN ('winter', 'spring', 'summer', 'fall')),
    season_year    INTEGER,
    aired_on       DATE,
    studio         TEXT,
    genres         TEXT      NOT NULL DEFAULT '[]',
    anilist_id     INTEGER   UNIQUE,
    mal_id         INTEGER,
    created_at     TIMESTAMP NOT NULL,
    updated_at     TIMESTAMP NOT NULL
);

-- Each time an anime was watched to its end. Curated by hand, as finished_entries: only explicit user
-- actions may write here.
CREATE TABLE anime_watches (
    id          INTEGER PRIMARY KEY,
    anime_id    INTEGER NOT NULL REFERENCES anime (id) ON DELETE CASCADE,
    started_on  DATE,
    finished_on DATE,
    notes       TEXT    NOT NULL DEFAULT '',
    rating      INTEGER CHECK (rating BETWEEN 1 AND 10)
);

CREATE INDEX anime_watches_anime ON anime_watches (anime_id);
