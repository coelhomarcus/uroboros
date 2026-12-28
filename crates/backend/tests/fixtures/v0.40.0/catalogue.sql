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
INSERT INTO _sqlx_migrations VALUES(1,'initial','2026-12-28 11:56:46',1,X'8aec57ea4b552b8779bdcedad2b22aab7ea1774c26f5ea0692745c06e0721ce4687f3a2e83d68280cfa3abdde158dcc8',1086333);
INSERT INTO _sqlx_migrations VALUES(2,'account covers','2026-12-28 11:56:46',1,X'ac64e699a4e43d8f44c63e871709151611f426749471375720274f0935c3c31817995fe8dabf4d425d6d145bac951ebb',495583);
INSERT INTO _sqlx_migrations VALUES(3,'account artwork','2026-12-28 11:56:46',1,X'cf2a4cad7c487d84a3fb6d732f0c7b14274bf726d4bce4e9e3972d844b04a702057f4c9d7a380a30bf53c35d3b1f1d31',278917);
INSERT INTO _sqlx_migrations VALUES(4,'icons','2026-12-28 11:56:46',1,X'ae3f98f4a9f27ce54d74ba2398f42541b637ee70c0a8e120ee617e6288f2b90f3705e9d8a0fdb1c0fa938fe26f55deaa',307792);
INSERT INTO _sqlx_migrations VALUES(5,'additions','2026-12-28 11:56:46',1,X'303dec64cac3e616a84ad4db935483d815215ba69343fdf9fdaccff2aa653c57efeb02bc535a443306d68904366077e1',269041);
INSERT INTO _sqlx_migrations VALUES(6,'download sources','2026-12-28 11:56:46',1,X'13da437e21e347e27e5e4bb0b1e73804d8abd1d8f2bdbbb33e4dfdb04d0b8280a8d8a20e7fe35dd9c688aa031cf85ad1',306041);
INSERT INTO _sqlx_migrations VALUES(7,'download parts','2026-12-28 11:56:46',1,X'04a6a28a4870931fdaafde3388cdeaf338b15ec714eec3e2918575fd1ac2153491db142f74cf771b3e8f7c5036756166',234417);
INSERT INTO _sqlx_migrations VALUES(8,'logos','2026-12-28 11:56:46',1,X'a95f89179f57d3c245a013d6c6260ebf672df88efe8cb1044b19bf70d1f00e8b83984c784df0e775f1916b1383506381',626083);
INSERT INTO _sqlx_migrations VALUES(9,'catalogue only','2026-12-28 11:56:46',1,X'9cf608ab946f3f3293b497ad0da3d7578ee1b14973c2ba60ed7e918ab5946bbc1811e74f9bb5528f1ca2de9495a31dcb',1387334);
INSERT INTO _sqlx_migrations VALUES(10,'boxes','2026-12-28 11:56:46',1,X'f6c1365f6416ae46813c721d56a1a5016edf711d39ba95044182c0d24836471bfac3f26c6effd8f047c5b4b7ba0a5b01',424000);
INSERT INTO _sqlx_migrations VALUES(11,'played on','2026-12-28 11:56:46',1,X'1762f4faf9542b11875a8368e95e6f3479cb8266903ae621d51e1da44ed41d32d0e963b10c34d4539e9cf3db3f81d9d6',236000);
INSERT INTO _sqlx_migrations VALUES(12,'box media','2026-12-28 11:56:46',1,X'a1420ddf81ad8719bd82390c05a5e16be6336c4cf8c96e0c15fc13fa73c74647601a6819e5e857c2a586abf6644dfceb',121500);
INSERT INTO _sqlx_migrations VALUES(13,'collections','2026-12-28 11:56:46',1,X'65e96125f87fe999ad9a576680e2aec8e0b160c14d1257d0febf101653ca3c80043a9a21a6431211f8b66d7692dcde5e',287500);
INSERT INTO _sqlx_migrations VALUES(14,'up next','2026-12-28 11:56:46',1,X'6af64e6999688745302164941e542eacdcfd8cc19be8a09f49221bb79b6810428d8a244bcbd76be75c3b014373bff7bb',144875);
INSERT INTO _sqlx_migrations VALUES(15,'gallery','2026-12-28 11:56:46',1,X'160914c14a570605b87499276cb88a9b9a70bf6c0d14fcaf6ddf541097329b1d6a939132c752a29843c419314f29e2a4',190167);
INSERT INTO _sqlx_migrations VALUES(16,'ongoing','2026-12-28 11:56:46',1,X'8c160ef5f7b5302fc42610fbe315299897892584b507b3c160f25954fb36a04d80490b74a357b04dd36cf1568d3e616f',676042);
INSERT INTO _sqlx_migrations VALUES(17,'gallery notes','2026-12-28 11:56:46',1,X'37c0c8127aeb1896f779f1c6b357946c0b7ed4f8df5ab3ea4ef62c964e2fe6d49b2105396dc474d4cb43317f9cb3af8b',277416);
INSERT INTO _sqlx_migrations VALUES(18,'price history','2026-12-28 11:56:46',1,X'3e5f4031bfc6a3c073b68ad4f9cff19bca4a17dbf010078acbffe46b9aded5ba249dc644d30b53e2c9bfd1e9c8ceaaf3',288791);
INSERT INTO _sqlx_migrations VALUES(19,'playstation price history','2026-12-28 11:56:46',1,X'5a81b006ccd3f556582f07891c4cee3ec98dd6614a09213a07c745bc01f6465bf4fcfd6dfcc6eca41fac9e0706d23b5b',258500);
INSERT INTO _sqlx_migrations VALUES(20,'game icons','2026-12-28 11:56:46',1,X'83c2c96bd6ad8bdab6a35b462243780eda9e70aee061c060177d7c9f62290b41601a77303b3925621daf922e823fa13c',195417);
INSERT INTO _sqlx_migrations VALUES(21,'completion','2026-12-28 11:56:46',1,X'bb1c9ef5df0d270c10657f7ede04af548fea74a6115b12ce17cfd05ca48a3f73ee1111800ba7bf9133a75cbd6bf516cd',353833);
INSERT INTO _sqlx_migrations VALUES(22,'medium','2026-12-28 11:56:46',1,X'43d206a8bdcfe50dc9f8d8a1a97a058e86bb767daf2ef8ee7e2b48978ad62f610c20d002f6c133c8f73ef17c59f6467d',332042);
INSERT INTO _sqlx_migrations VALUES(23,'collection tiers','2026-12-28 11:56:46',1,X'7b9ce30bceb780f44966e0986e4b8d3dc3358f0a1c333123d4c4a1840ea5fd07f112ce54806e46ab5e00c24732f88b76',497042);
INSERT INTO _sqlx_migrations VALUES(24,'anime','2026-12-28 11:56:46',1,X'59d7e012c41e02c333df8d517c2fd27bec497e3d1469c98e456cdf748bbf145ab64b1099c6e520d9ad5600ee7463a871',363834);
INSERT INTO _sqlx_migrations VALUES(25,'manga','2026-12-28 11:56:46',1,X'9d31adf52e3a731d067c093ced70d3ed213718c0c7fc6120e0e4a537b517aeda35ae5dfa0f0ecf0d4b328f330f2abade',359042);
INSERT INTO _sqlx_migrations VALUES(26,'media gallery','2026-12-28 11:56:46',1,X'a41efffae087ee18d13f7d437d15a56699a24bc9cf89fe4c96cedca60fbf8dfda471e84138c65392d0a3a22fd1a21bc8',1109791);
INSERT INTO _sqlx_migrations VALUES(27,'box regions','2026-12-28 11:56:46',1,X'73423d680c3e9dedc4cf62e2234a00ecaa9f9e49ce999a973cad542958b260fc22ff63ecb2fb5006702d862c6ed63a88',142166);
INSERT INTO _sqlx_migrations VALUES(28,'comics','2026-12-28 11:56:46',1,X'8dbcc7f00cc5c0b9e83ccf6867ea4242fa1101fc17a06ae09e28eba3d1feb7777a131ef7dd2ed7f84f440015614fc20a',1398583);
CREATE TABLE finished_entries (
    id          INTEGER PRIMARY KEY,
    game_id     INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    started_on  DATE,
    finished_on DATE,
    platform    TEXT,
    notes       TEXT    NOT NULL DEFAULT '',
    rating      INTEGER CHECK (rating BETWEEN 1 AND 10)
, played_on TEXT, completion TEXT CHECK (completion IN ('story', 'extras', 'full')));
INSERT INTO finished_entries VALUES(1,2,'2026-02-01','2026-02-09','PS5','Final A, com a DLC',NULL,NULL,NULL);
INSERT INTO finished_entries VALUES(2,3,'2026-01-05','2026-01-12','PC','',NULL,NULL,NULL);
INSERT INTO finished_entries VALUES(3,3,'2019-06-02','2019-06-20','PS4','Primeira vez',NULL,NULL,NULL);
INSERT INTO finished_entries VALUES(4,4,NULL,'2023-05-05','PC','',NULL,NULL,NULL);
INSERT INTO finished_entries VALUES(5,5,'2025-06-08','2025-06-08','PC','',NULL,NULL,NULL);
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
CREATE TABLE collections (
    id         INTEGER   PRIMARY KEY,
    name       TEXT      NOT NULL CHECK (trim(name) <> ''),
    created_at TIMESTAMP NOT NULL
);
INSERT INTO collections VALUES(1,'Favoritos','2026-12-28T11:56:46.924945+00:00');
CREATE TABLE collection_games (
    collection_id INTEGER NOT NULL REFERENCES collections (id) ON DELETE CASCADE,
    game_id       INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    position      INTEGER NOT NULL, tier TEXT CHECK (tier IN ('s', 'a', 'b', 'c', 'd')),
    PRIMARY KEY (collection_id, game_id)
);
INSERT INTO collection_games VALUES(1,4,1,NULL);
INSERT INTO collection_games VALUES(1,3,2,NULL);
CREATE TABLE up_next (
    game_id  INTEGER PRIMARY KEY REFERENCES games (id) ON DELETE CASCADE,
    position INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS "games" (
    id             INTEGER   PRIMARY KEY,
    title          TEXT      NOT NULL CHECK (trim(title) <> ''),
    -- NULL means "in the catalogue, not in the backlog". There is no finished status:
    -- see finished_entries.
    status         TEXT      CHECK (status IN ('playing', 'ongoing', 'backlog', 'wishlist', 'paused', 'dropped')),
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
    updated_at     TIMESTAMP NOT NULL,
    logo_url       TEXT,
    logo_place     TEXT,
    box_art        TEXT
, medium TEXT CHECK (medium IN ('physical', 'digital', 'subscription', 'borrowed')));
INSERT INTO games VALUES(1,'Space Courier','playing','PC','2026-03-10','',NULL,0,NULL,NULL,NULL,NULL,'[]',NULL,NULL,NULL,NULL,'2026-12-28T11:56:46.920758+00:00','2026-12-28T11:56:46.920758+00:00',NULL,NULL,NULL,NULL);
INSERT INTO games VALUES(2,'Iron Lighthouse',NULL,'PS5',NULL,'',NULL,0,NULL,NULL,NULL,NULL,'[]',NULL,NULL,NULL,NULL,'2026-12-28T11:56:46.921696+00:00','2026-12-28T11:56:46.921696+00:00',NULL,NULL,NULL,NULL);
INSERT INTO games VALUES(3,'Echoes of Dust',NULL,'PC',NULL,'',NULL,0,NULL,NULL,NULL,NULL,'[]',NULL,NULL,NULL,NULL,'2026-12-28T11:56:46.922322+00:00','2026-12-28T11:56:46.922322+00:00',NULL,NULL,NULL,NULL);
INSERT INTO games VALUES(4,'Backwards Clock',NULL,'PC',NULL,'',NULL,0,NULL,NULL,NULL,NULL,'[]',NULL,NULL,NULL,NULL,'2026-12-28T11:56:46.922818+00:00','2026-12-28T11:56:46.922818+00:00',NULL,NULL,NULL,NULL);
INSERT INTO games VALUES(5,'幽霊の家',NULL,'PC',NULL,'',NULL,0,NULL,NULL,NULL,NULL,'[]',NULL,NULL,NULL,NULL,'2026-12-28T11:56:46.923160+00:00','2026-12-28T11:56:46.923160+00:00',NULL,NULL,NULL,NULL);
CREATE TABLE price_history (
    steam_app_id     INTEGER NOT NULL,
    seen_on          DATE    NOT NULL,
    currency         TEXT    NOT NULL,
    current          INTEGER NOT NULL,
    initial          INTEGER NOT NULL,
    discount_percent INTEGER NOT NULL,
    PRIMARY KEY (steam_app_id, seen_on)
);
CREATE TABLE playstation_price_history (
    product_id       TEXT    NOT NULL,
    seen_on          DATE    NOT NULL,
    currency         TEXT    NOT NULL,
    current          INTEGER NOT NULL,
    initial          INTEGER NOT NULL,
    discount_percent INTEGER NOT NULL,
    PRIMARY KEY (product_id, seen_on)
);
CREATE TABLE game_icons (
    game      TEXT PRIMARY KEY,
    icon_url  TEXT,
    looked_at TEXT NOT NULL
);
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
INSERT INTO anime VALUES(1,'Cowboy Bebop',NULL,NULL,NULL,'tv',26,0,NULL,'',NULL,0,NULL,NULL,NULL,NULL,NULL,NULL,'[]',NULL,NULL,'2026-12-28T11:56:46.925800+00:00','2026-12-28T11:56:46.925800+00:00');
CREATE TABLE anime_watches (
    id          INTEGER PRIMARY KEY,
    anime_id    INTEGER NOT NULL REFERENCES anime (id) ON DELETE CASCADE,
    started_on  DATE,
    finished_on DATE,
    notes       TEXT    NOT NULL DEFAULT '',
    rating      INTEGER CHECK (rating BETWEEN 1 AND 10)
);
INSERT INTO anime_watches VALUES(1,1,NULL,'2026-04-02','',10);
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
INSERT INTO manga VALUES(1,'Yotsuba&!',NULL,NULL,NULL,NULL,NULL,NULL,NULL,0,NULL,'',NULL,0,NULL,NULL,NULL,NULL,'[]',NULL,NULL,'2026-12-28T11:56:46.926323+00:00','2026-12-28T11:56:46.926323+00:00');
CREATE TABLE manga_reads (
    id          INTEGER PRIMARY KEY,
    manga_id    INTEGER NOT NULL REFERENCES manga (id) ON DELETE CASCADE,
    started_on  DATE,
    finished_on DATE,
    notes       TEXT    NOT NULL DEFAULT '',
    rating      INTEGER CHECK (rating BETWEEN 1 AND 10)
);
INSERT INTO manga_reads VALUES(1,1,NULL,'2026-05-01','',NULL);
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
INSERT INTO comics VALUES(1,'Watchmen',NULL,12,0,0,NULL,'',NULL,0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,'2026-12-28T11:56:46.926728+00:00','2026-12-28T11:56:46.926728+00:00');
CREATE TABLE comic_reads (
    id          INTEGER PRIMARY KEY,
    comic_id    INTEGER NOT NULL REFERENCES comics (id) ON DELETE CASCADE,
    started_on  DATE,
    finished_on DATE,
    notes       TEXT    NOT NULL DEFAULT '',
    rating      INTEGER CHECK (rating BETWEEN 1 AND 10)
);
INSERT INTO comic_reads VALUES(1,1,NULL,'2026-06-01','',9);
CREATE TABLE IF NOT EXISTS "gallery_images" (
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
INSERT INTO gallery_images VALUES(1,4,NULL,NULL,NULL,'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa','png',1,'2026-12-28T11:56:46.927202+00:00','');
INSERT INTO gallery_images VALUES(2,NULL,1,NULL,NULL,'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb','png',2,'2026-12-28T11:56:46.927558+00:00','');
INSERT INTO gallery_images VALUES(3,NULL,NULL,1,NULL,'cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc','png',3,'2026-12-28T11:56:46.927888+00:00','');
INSERT INTO gallery_images VALUES(4,NULL,NULL,NULL,1,'dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd','png',4,'2026-12-28T11:56:46.928121+00:00','');
CREATE INDEX finished_entries_game ON finished_entries (game_id);
CREATE INDEX platform_games_game ON platform_games (game_id);
CREATE INDEX platform_games_finished ON platform_games (finished_id);
CREATE UNIQUE INDEX collections_name ON collections (name COLLATE NOCASE);
CREATE INDEX collection_games_game ON collection_games (game_id);
CREATE INDEX anime_watches_anime ON anime_watches (anime_id);
CREATE INDEX manga_reads_manga ON manga_reads (manga_id);
CREATE INDEX comic_reads_comic ON comic_reads (comic_id);
CREATE INDEX gallery_images_game ON gallery_images (game_id, position);
CREATE INDEX gallery_images_anime ON gallery_images (anime_id, position);
CREATE INDEX gallery_images_manga ON gallery_images (manga_id, position);
CREATE INDEX gallery_images_comic ON gallery_images (comic_id, position);
COMMIT;
