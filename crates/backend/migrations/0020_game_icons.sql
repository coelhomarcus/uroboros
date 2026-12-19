-- The small square icon of each game, as SteamGridDB draws it, shown beside its name where the name is
-- small, such as under a screenshot. Kept as page_art is, by Steam app or normalised title.
CREATE TABLE game_icons (
    game      TEXT PRIMARY KEY,
    icon_url  TEXT,
    looked_at TEXT NOT NULL
);
