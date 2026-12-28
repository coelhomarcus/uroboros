-- The comics of the catalogue: a series or a book each, as Comic Vine counts its volumes. Added by
-- hand: no account is ever read. Comic Vine is only where what describes one is looked up.
CREATE TABLE comics (
    id             INTEGER   PRIMARY KEY,
    title          TEXT      NOT NULL CHECK (trim(title) <> ''),
    -- NULL means "in the catalogue, nowhere in particular". There is no read status: see
    -- comic_reads.
    status         TEXT      CHECK (status IN ('reading', 'planning', 'paused', 'dropped')),
    -- How many came out until now. NULL when nobody knows.
    issues         INTEGER   CHECK (issues > 0),
    -- More are coming, so the issues there are now are not all there will be.
    is_ongoing     BOOLEAN   NOT NULL DEFAULT FALSE,
    -- The issues the user read this time, counted by hand.
    progress       INTEGER   NOT NULL DEFAULT 0 CHECK (progress >= 0),
    started_on     DATE,
    notes          TEXT      NOT NULL DEFAULT '',
    cover_url      TEXT,
    cover_explicit BOOLEAN   NOT NULL DEFAULT FALSE,
    banner_url     TEXT,
    summary        TEXT,
    -- The year its first issue came out, which tells it from another of the same name.
    start_year     INTEGER,
    -- When its first issue came out.
    published_on   DATE,
    publisher      TEXT,
    authors        TEXT,
    comicvine_id   INTEGER   UNIQUE,
    created_at     TIMESTAMP NOT NULL,
    updated_at     TIMESTAMP NOT NULL
);

-- Each time a comic was read to its end. Curated by hand, as finished_entries: only explicit user
-- actions may write here.
CREATE TABLE comic_reads (
    id          INTEGER PRIMARY KEY,
    comic_id    INTEGER NOT NULL REFERENCES comics (id) ON DELETE CASCADE,
    started_on  DATE,
    finished_on DATE,
    notes       TEXT    NOT NULL DEFAULT '',
    rating      INTEGER CHECK (rating BETWEEN 1 AND 10)
);

CREATE INDEX comic_reads_comic ON comic_reads (comic_id);

-- The gallery takes the user's images of a comic too. An image is of one of the four, and goes with
-- it. SQLite cannot change a CHECK, so the table is made again; nothing refers to it.
CREATE TABLE gallery_images_new (
    id       INTEGER   PRIMARY KEY,
    game_id  INTEGER   REFERENCES games (id) ON DELETE CASCADE,
    anime_id INTEGER   REFERENCES anime (id) ON DELETE CASCADE,
    manga_id INTEGER   REFERENCES manga (id) ON DELETE CASCADE,
    comic_id INTEGER   REFERENCES comics (id) ON DELETE CASCADE,
    hash     TEXT      NOT NULL CHECK (length(hash) = 64),
    format   TEXT      NOT NULL CHECK (format IN ('png', 'jpg', 'webp', 'gif')),
    position INTEGER   NOT NULL,
    added_at TIMESTAMP NOT NULL,
    note     TEXT      NOT NULL DEFAULT '',
    CHECK ((game_id IS NOT NULL) + (anime_id IS NOT NULL) + (manga_id IS NOT NULL)
           + (comic_id IS NOT NULL) = 1)
);
INSERT INTO gallery_images_new (id, game_id, anime_id, manga_id, hash, format, position, added_at,
                                note)
SELECT id, game_id, anime_id, manga_id, hash, format, position, added_at, note FROM gallery_images;
DROP TABLE gallery_images;
ALTER TABLE gallery_images_new RENAME TO gallery_images;
CREATE INDEX gallery_images_game ON gallery_images (game_id, position);
CREATE INDEX gallery_images_anime ON gallery_images (anime_id, position);
CREATE INDEX gallery_images_manga ON gallery_images (manga_id, position);
CREATE INDEX gallery_images_comic ON gallery_images (comic_id, position);
