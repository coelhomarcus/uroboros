-- The manga of the catalogue, light novels and one-shots with them, as AniList counts them. Added by
-- hand: no account is ever read. AniList is only where what describes one is looked up.
CREATE TABLE manga (
    id             INTEGER   PRIMARY KEY,
    title          TEXT      NOT NULL CHECK (trim(title) <> ''),
    title_romaji   TEXT,
    title_native   TEXT,
    -- NULL means "in the catalogue, nowhere in particular". There is no read status: see
    -- manga_reads.
    status         TEXT      CHECK (status IN ('reading', 'planning', 'paused', 'dropped')),
    format         TEXT      CHECK (format IN ('manga', 'novel', 'one_shot')),
    -- Where it comes from, as AniList says: JP, KR, CN or TW. A Korean one is a manhwa.
    country        TEXT,
    -- How many there are. NULL while it goes on, or when AniList does not know.
    chapters       INTEGER   CHECK (chapters > 0),
    volumes        INTEGER   CHECK (volumes > 0),
    -- The chapters the user read this time, counted by hand.
    progress       INTEGER   NOT NULL DEFAULT 0 CHECK (progress >= 0),
    started_on     DATE,
    notes          TEXT      NOT NULL DEFAULT '',
    cover_url      TEXT,
    cover_explicit BOOLEAN   NOT NULL DEFAULT FALSE,
    banner_url     TEXT,
    summary        TEXT,
    -- When its first chapter came out.
    published_on   DATE,
    authors        TEXT,
    genres         TEXT      NOT NULL DEFAULT '[]',
    anilist_id     INTEGER   UNIQUE,
    mal_id         INTEGER,
    created_at     TIMESTAMP NOT NULL,
    updated_at     TIMESTAMP NOT NULL
);

-- Each time a manga was read to its end. Curated by hand, as finished_entries: only explicit user
-- actions may write here.
CREATE TABLE manga_reads (
    id          INTEGER PRIMARY KEY,
    manga_id    INTEGER NOT NULL REFERENCES manga (id) ON DELETE CASCADE,
    started_on  DATE,
    finished_on DATE,
    notes       TEXT    NOT NULL DEFAULT '',
    rating      INTEGER CHECK (rating BETWEEN 1 AND 10)
);

CREATE INDEX manga_reads_manga ON manga_reads (manga_id);
