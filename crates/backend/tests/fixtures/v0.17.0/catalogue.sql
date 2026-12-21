PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
CREATE TABLE _sqlx_migrations (
    version BIGINT PRIMARY KEY,
    description TEXT NOT NULL,
    installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    success BOOLEAN NOT NULL,
    checksum BLOB NOT NULL,
    execution_time BIGINT NOT NULL
);
INSERT INTO _sqlx_migrations VALUES(1,'initial','2026-12-21 23:00:35',1,X'8aec57ea4b552b8779bdcedad2b22aab7ea1774c26f5ea0692745c06e0721ce4687f3a2e83d68280cfa3abdde158dcc8',978000);
INSERT INTO _sqlx_migrations VALUES(2,'account covers','2026-12-21 23:00:35',1,X'ac64e699a4e43d8f44c63e871709151611f426749471375720274f0935c3c31817995fe8dabf4d425d6d145bac951ebb',344750);
INSERT INTO _sqlx_migrations VALUES(3,'account artwork','2026-12-21 23:00:35',1,X'cf2a4cad7c487d84a3fb6d732f0c7b14274bf726d4bce4e9e3972d844b04a702057f4c9d7a380a30bf53c35d3b1f1d31',232292);
INSERT INTO _sqlx_migrations VALUES(4,'icons','2026-12-21 23:00:35',1,X'ae3f98f4a9f27ce54d74ba2398f42541b637ee70c0a8e120ee617e6288f2b90f3705e9d8a0fdb1c0fa938fe26f55deaa',349583);
INSERT INTO _sqlx_migrations VALUES(5,'additions','2026-12-21 23:00:35',1,X'303dec64cac3e616a84ad4db935483d815215ba69343fdf9fdaccff2aa653c57efeb02bc535a443306d68904366077e1',276167);
INSERT INTO _sqlx_migrations VALUES(6,'download sources','2026-12-21 23:00:35',1,X'13da437e21e347e27e5e4bb0b1e73804d8abd1d8f2bdbbb33e4dfdb04d0b8280a8d8a20e7fe35dd9c688aa031cf85ad1',322583);
INSERT INTO _sqlx_migrations VALUES(7,'download parts','2026-12-21 23:00:35',1,X'04a6a28a4870931fdaafde3388cdeaf338b15ec714eec3e2918575fd1ac2153491db142f74cf771b3e8f7c5036756166',285208);
INSERT INTO _sqlx_migrations VALUES(8,'logos','2026-12-21 23:00:35',1,X'a95f89179f57d3c245a013d6c6260ebf672df88efe8cb1044b19bf70d1f00e8b83984c784df0e775f1916b1383506381',660166);
INSERT INTO _sqlx_migrations VALUES(9,'catalogue only','2026-12-21 23:00:35',1,X'9cf608ab946f3f3293b497ad0da3d7578ee1b14973c2ba60ed7e918ab5946bbc1811e74f9bb5528f1ca2de9495a31dcb',1427750);
INSERT INTO _sqlx_migrations VALUES(10,'boxes','2026-12-21 23:00:35',1,X'f6c1365f6416ae46813c721d56a1a5016edf711d39ba95044182c0d24836471bfac3f26c6effd8f047c5b4b7ba0a5b01',438042);
INSERT INTO _sqlx_migrations VALUES(11,'played on','2026-12-21 23:00:35',1,X'1762f4faf9542b11875a8368e95e6f3479cb8266903ae621d51e1da44ed41d32d0e963b10c34d4539e9cf3db3f81d9d6',260750);
INSERT INTO _sqlx_migrations VALUES(12,'box media','2026-12-21 23:00:35',1,X'a1420ddf81ad8719bd82390c05a5e16be6336c4cf8c96e0c15fc13fa73c74647601a6819e5e857c2a586abf6644dfceb',152541);
CREATE TABLE games (
    id             INTEGER   PRIMARY KEY,
    title          TEXT      NOT NULL CHECK (trim(title) <> ''),
    -- NULL means "in the catalogue, not in the backlog". There is no finished status:
    -- see finished_entries.
    status         TEXT      CHECK (status IN ('playing', 'backlog', 'wishlist', 'paused', 'dropped')),
    platform       TEXT,
    started_on     DATE,
    notes          TEXT      NOT NULL DEFAULT '',
    cover_url      TEXT,
    cover_explicit BOOLEAN   NOT NULL DEFAULT FALSE,
    hero_url       TEXT,
    summary        TEXT,
    release_date   DATE,
    developer      TEXT,
    genres         TEXT      NOT NULL DEFAULT '[]',
    igdb_id        INTEGER,
    vndb_id        TEXT,
    steam_app_id   INTEGER,
    -- How long a game takes, as IGDB or HowLongToBeat reported it. Empty until it is looked up.
    time_to_beat   TEXT,
    created_at     TIMESTAMP NOT NULL,
    updated_at     TIMESTAMP NOT NULL
, logo_url TEXT, logo_place TEXT, box_art TEXT);
INSERT INTO games VALUES(1,'Space Courier','playing','PC','2026-03-10','',NULL,0,NULL,NULL,NULL,NULL,'[]',NULL,NULL,NULL,NULL,'2026-12-21T23:00:35.832375+00:00','2026-12-21T23:00:35.832375+00:00',NULL,NULL,NULL);
INSERT INTO games VALUES(2,'Iron Lighthouse',NULL,'PS5',NULL,'',NULL,0,NULL,NULL,NULL,NULL,'[]',NULL,NULL,NULL,NULL,'2026-12-21T23:00:35.833469+00:00','2026-12-21T23:00:35.833469+00:00',NULL,NULL,NULL);
INSERT INTO games VALUES(3,'Echoes of Dust',NULL,'PC',NULL,'',NULL,0,NULL,NULL,NULL,NULL,'[]',NULL,NULL,NULL,NULL,'2026-12-21T23:00:35.834328+00:00','2026-12-21T23:00:35.834328+00:00',NULL,NULL,NULL);
INSERT INTO games VALUES(4,'Backwards Clock',NULL,'PC',NULL,'',NULL,0,NULL,NULL,NULL,NULL,'[]',NULL,NULL,NULL,NULL,'2026-12-21T23:00:35.835571+00:00','2026-12-21T23:00:35.835571+00:00',NULL,NULL,NULL);
INSERT INTO games VALUES(5,'幽霊の家',NULL,'PC',NULL,'',NULL,0,NULL,NULL,NULL,NULL,'[]',NULL,NULL,NULL,NULL,'2026-12-21T23:00:35.836301+00:00','2026-12-21T23:00:35.836301+00:00',NULL,NULL,NULL);
CREATE TABLE finished_entries (
    id          INTEGER PRIMARY KEY,
    game_id     INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    started_on  DATE,
    finished_on DATE,
    platform    TEXT,
    notes       TEXT    NOT NULL DEFAULT '',
    rating      INTEGER CHECK (rating BETWEEN 1 AND 10)
, played_on TEXT);
INSERT INTO finished_entries VALUES(1,2,'2026-02-01','2026-02-09','PS5','Final A, com a DLC',NULL,NULL);
INSERT INTO finished_entries VALUES(2,3,'2026-01-05','2026-01-12','PC','',NULL,NULL);
INSERT INTO finished_entries VALUES(3,3,'2019-06-02','2019-06-20','PS4','Primeira vez',NULL,NULL);
INSERT INTO finished_entries VALUES(4,4,NULL,'2023-05-05','PC','',NULL,NULL);
INSERT INTO finished_entries VALUES(5,5,'2025-06-08','2025-06-08','PC','',NULL,NULL);
CREATE TABLE platform_games (
    platform           TEXT      NOT NULL CHECK (platform IN ('steam', 'playstation', 'vndb', 'jast')),
    external_id        TEXT      NOT NULL,
    name               TEXT      NOT NULL,
    -- An account can report more than the games it owns: wishlists and, on VNDB, reading progress.
    list               TEXT      NOT NULL DEFAULT 'library'
        CHECK (list IN ('library', 'playing', 'finished', 'paused', 'dropped', 'wishlist')),
    image_url          TEXT,
    image_explicit     BOOLEAN   NOT NULL DEFAULT FALSE,
    playtime_minutes   INTEGER   NOT NULL DEFAULT 0,
    last_played_at     TIMESTAMP,
    trophy_progress    INTEGER,
    system             TEXT,
    added_at           TIMESTAMP,
    started_on         DATE,
    finished_on        DATE,
    rating             INTEGER   CHECK (rating BETWEEN 1 AND 10),
    -- Other names of the game, to recognise it under the title the user gave it.
    alternative_titles TEXT      NOT NULL DEFAULT '[]',
    game_id            INTEGER   REFERENCES games (id) ON DELETE SET NULL,
    -- An account game can stand for one playthrough of "Jogos Zerados", not only for a game.
    finished_id        INTEGER   REFERENCES finished_entries (id) ON DELETE SET NULL,
    -- The user undid the link, so syncs must not make it again.
    unlinked           BOOLEAN   NOT NULL DEFAULT FALSE,
    -- Lent by another member of the Steam family, not owned.
    shared             BOOLEAN   NOT NULL DEFAULT FALSE,
    -- The PlayStation trophy list (npCommunicationId), to read the trophies of the game.
    trophy_id          TEXT,
    -- When the store says an account game comes out, as precisely as it says it.
    release            TEXT, cover_url TEXT,
    PRIMARY KEY (platform, external_id)
);
CREATE TABLE hidden_platform_games (
    platform    TEXT      NOT NULL,
    external_id TEXT      NOT NULL,
    hidden_at   TIMESTAMP NOT NULL,
    PRIMARY KEY (platform, external_id)
);
CREATE TABLE translations (
    source     TEXT      PRIMARY KEY,
    translated TEXT      NOT NULL,
    created_at TIMESTAMP NOT NULL
);
CREATE TABLE account_artwork (
    platform       TEXT    NOT NULL,
    external_id    TEXT    NOT NULL,
    cover_url      TEXT,
    cover_explicit BOOLEAN NOT NULL DEFAULT FALSE,
    hero_url       TEXT, logo_url TEXT, logo_place TEXT,
    PRIMARY KEY (platform, external_id)
);
CREATE TABLE page_art (
    -- A Steam app, or the title in the form titles are compared in, as in `icons`.
    game TEXT PRIMARY KEY,
    logo_url TEXT,
    hero_url TEXT,
    looked_at TEXT NOT NULL
);
CREATE TABLE novel_boxes (
    novel TEXT PRIMARY KEY,
    boxes TEXT NOT NULL,
    looked_at TEXT NOT NULL
);
CREATE TABLE launchbox_games (
    id INTEGER PRIMARY KEY,
    system TEXT NOT NULL,
    year INTEGER,
    explicit BOOLEAN NOT NULL,
    -- JSON, the best first: where it was sold and the files of its front, its spine and its back, of
    -- which only the front is always there.
    boxes TEXT NOT NULL
);
CREATE TABLE launchbox_titles (
    title TEXT NOT NULL,
    game INTEGER NOT NULL,
    PRIMARY KEY (title, game)
) WITHOUT ROWID;
CREATE TABLE launchbox_reads (
    read_at TEXT NOT NULL
);
CREATE INDEX finished_entries_game ON finished_entries (game_id);
CREATE INDEX platform_games_game ON platform_games (game_id);
CREATE INDEX platform_games_finished ON platform_games (finished_id);
COMMIT;
