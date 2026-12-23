-- The gallery takes the user's images of an anime or a manga too. An image is of one of the three,
-- and goes with it. SQLite cannot take NOT NULL off a column, so the table is made again; nothing
-- refers to it.
CREATE TABLE gallery_images_new (
    id       INTEGER   PRIMARY KEY,
    game_id  INTEGER   REFERENCES games (id) ON DELETE CASCADE,
    anime_id INTEGER   REFERENCES anime (id) ON DELETE CASCADE,
    manga_id INTEGER   REFERENCES manga (id) ON DELETE CASCADE,
    hash     TEXT      NOT NULL CHECK (length(hash) = 64),
    format   TEXT      NOT NULL CHECK (format IN ('png', 'jpg', 'webp', 'gif')),
    position INTEGER   NOT NULL,
    added_at TIMESTAMP NOT NULL,
    note     TEXT      NOT NULL DEFAULT '',
    CHECK ((game_id IS NOT NULL) + (anime_id IS NOT NULL) + (manga_id IS NOT NULL) = 1)
);
INSERT INTO gallery_images_new (id, game_id, hash, format, position, added_at, note)
SELECT id, game_id, hash, format, position, added_at, note FROM gallery_images;
DROP TABLE gallery_images;
ALTER TABLE gallery_images_new RENAME TO gallery_images;
CREATE INDEX gallery_images_game ON gallery_images (game_id, position);
CREATE INDEX gallery_images_anime ON gallery_images (anime_id, position);
CREATE INDEX gallery_images_manga ON gallery_images (manga_id, position);
