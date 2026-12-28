-- The films and the series of the catalogue, apart: a film has nothing to count, and a series is one
-- with all its seasons. Added by hand: no account is ever read. TMDB is only where what describes one
-- is looked up, and numbers the two apart.
CREATE TABLE films (
    id             INTEGER   PRIMARY KEY,
    title          TEXT      NOT NULL CHECK (trim(title) <> ''),
    title_original TEXT,
    -- NULL means "in the catalogue, nowhere in particular". There is no watched status: see
    -- film_watches.
    status         TEXT      CHECK (status IN ('watching', 'planning', 'paused', 'dropped')),
    started_on     DATE,
    notes          TEXT      NOT NULL DEFAULT '',
    cover_url      TEXT,
    cover_explicit BOOLEAN   NOT NULL DEFAULT FALSE,
    banner_url     TEXT,
    summary        TEXT,
    released_on    DATE,
    minutes        INTEGER   CHECK (minutes > 0),
    directors      TEXT,
    studio         TEXT,
    genres         TEXT      NOT NULL DEFAULT '[]',
    tmdb_id        INTEGER   UNIQUE,
    created_at     TIMESTAMP NOT NULL,
    updated_at     TIMESTAMP NOT NULL
);

CREATE TABLE series (
    id             INTEGER   PRIMARY KEY,
    title          TEXT      NOT NULL CHECK (trim(title) <> ''),
    title_original TEXT,
    status         TEXT      CHECK (status IN ('watching', 'planning', 'paused', 'dropped')),
    -- How many aired until now, of every season. NULL when nobody knows.
    episodes       INTEGER   CHECK (episodes > 0),
    -- How many episodes each season has, in order, as JSON.
    seasons        TEXT      NOT NULL DEFAULT '[]',
    -- More are coming, so the episodes there are now are not all there will be.
    is_ongoing     BOOLEAN   NOT NULL DEFAULT FALSE,
    -- The episodes the user watched this time, counted by hand from the first of all.
    progress       INTEGER   NOT NULL DEFAULT 0 CHECK (progress >= 0),
    started_on     DATE,
    notes          TEXT      NOT NULL DEFAULT '',
    cover_url      TEXT,
    cover_explicit BOOLEAN   NOT NULL DEFAULT FALSE,
    banner_url     TEXT,
    summary        TEXT,
    released_on    DATE,
    -- How long an episode is.
    minutes        INTEGER   CHECK (minutes > 0),
    creators       TEXT,
    network        TEXT,
    genres         TEXT      NOT NULL DEFAULT '[]',
    tmdb_id        INTEGER   UNIQUE,
    created_at     TIMESTAMP NOT NULL,
    updated_at     TIMESTAMP NOT NULL
);

-- Each time one was watched to its end. Curated by hand, as finished_entries: only explicit user
-- actions may write here.
CREATE TABLE film_watches (
    id          INTEGER PRIMARY KEY,
    film_id     INTEGER NOT NULL REFERENCES films (id) ON DELETE CASCADE,
    started_on  DATE,
    finished_on DATE,
    notes       TEXT    NOT NULL DEFAULT '',
    rating      INTEGER CHECK (rating BETWEEN 1 AND 10)
);

CREATE INDEX film_watches_film ON film_watches (film_id);

CREATE TABLE series_watches (
    id          INTEGER PRIMARY KEY,
    series_id   INTEGER NOT NULL REFERENCES series (id) ON DELETE CASCADE,
    started_on  DATE,
    finished_on DATE,
    notes       TEXT    NOT NULL DEFAULT '',
    rating      INTEGER CHECK (rating BETWEEN 1 AND 10)
);

CREATE INDEX series_watches_series ON series_watches (series_id);

-- The gallery takes the user's images of a film or a series too. An image is of one of the six, and
-- goes with it. SQLite cannot change a CHECK, so the table is made again; nothing refers to it.
CREATE TABLE gallery_images_new (
    id        INTEGER   PRIMARY KEY,
    game_id   INTEGER   REFERENCES games (id) ON DELETE CASCADE,
    anime_id  INTEGER   REFERENCES anime (id) ON DELETE CASCADE,
    manga_id  INTEGER   REFERENCES manga (id) ON DELETE CASCADE,
    comic_id  INTEGER   REFERENCES comics (id) ON DELETE CASCADE,
    film_id   INTEGER   REFERENCES films (id) ON DELETE CASCADE,
    series_id INTEGER   REFERENCES series (id) ON DELETE CASCADE,
    hash      TEXT      NOT NULL CHECK (length(hash) = 64),
    format    TEXT      NOT NULL CHECK (format IN ('png', 'jpg', 'webp', 'gif')),
    position  INTEGER   NOT NULL,
    added_at  TIMESTAMP NOT NULL,
    note      TEXT      NOT NULL DEFAULT '',
    CHECK ((game_id IS NOT NULL) + (anime_id IS NOT NULL) + (manga_id IS NOT NULL)
           + (comic_id IS NOT NULL) + (film_id IS NOT NULL) + (series_id IS NOT NULL) = 1)
);
INSERT INTO gallery_images_new (id, game_id, anime_id, manga_id, comic_id, hash, format, position,
                                added_at, note)
SELECT id, game_id, anime_id, manga_id, comic_id, hash, format, position, added_at, note
FROM gallery_images;
DROP TABLE gallery_images;
ALTER TABLE gallery_images_new RENAME TO gallery_images;
CREATE INDEX gallery_images_game ON gallery_images (game_id, position);
CREATE INDEX gallery_images_anime ON gallery_images (anime_id, position);
CREATE INDEX gallery_images_manga ON gallery_images (manga_id, position);
CREATE INDEX gallery_images_comic ON gallery_images (comic_id, position);
CREATE INDEX gallery_images_film ON gallery_images (film_id, position);
CREATE INDEX gallery_images_series ON gallery_images (series_id, position);
