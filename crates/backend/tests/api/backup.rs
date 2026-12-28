//! Backups: a round trip, the ones every released version wrote, and the broken ones refused.

use super::*;

/// Exported, restored into another database and exported again, a catalogue comes back the
/// same: ids, links, playthroughs, hidden account games and times included.
#[tokio::test]
async fn backup_round_trips_through_restore() {
    let app = TestApp::new().await;
    app.seed().await;
    app.mock_psn().await;
    let sync = "/api/platform-games/sync/playstation";
    let _: SyncReport = app.ok(Method::POST, sync, Value::Null).await;
    let library = app.library().await;
    let echoes = library
        .games
        .iter()
        .find(|game| game.data.title == "Echoes of Dust")
        .unwrap()
        .id;
    let playthrough = library
        .finished
        .iter()
        .find(|entry| entry.data.game_id == echoes)
        .unwrap()
        .id;
    let account_game = |name: &str| {
        let found = library.platform_games.iter().find(|game| game.name == name);
        found.unwrap().external_id.clone()
    };
    let (astro, old) = (account_game("ASTRO BOT"), account_game("Old Game"));
    let _: PlatformGame = app
        .ok(
            Method::PUT,
            "/api/platform-games/link",
            json!({ "platform": "playstation", "external_id": astro, "game_id": echoes,
                    "finished_id": playthrough }),
        )
        .await;
    let _: PlatformGame = app
        .ok(
            Method::PUT,
            "/api/platform-games/hidden",
            json!({ "platform": "playstation", "external_id": old, "hidden": true }),
        )
        .await;
    let _: PlatformGame = app
        .ok(
            Method::PUT,
            "/api/platform-games/artwork",
            json!({ "platform": "playstation", "external_id": old,
                    "cover_url": "https://cdn/cover.png", "hero_url": null }),
        )
        .await;

    let souls: Collection = app
        .ok(
            Method::POST,
            "/api/collections",
            json!({ "name": "Soulslike" }),
        )
        .await;
    for game in [echoes, library.games[0].id] {
        let uri = format!("/api/collections/{}/games/{game}", souls.id);
        let _: Collection = app.ok(Method::PUT, &uri, Value::Null).await;
    }

    let other = library.games.iter().find(|game| game.id != echoes).unwrap();
    let queue = [other.id, echoes];
    let _: Vec<i64> = app.ok(Method::PUT, "/api/up-next", json!(queue)).await;
    for (game, digit) in [(echoes, "a"), (other.id, "b"), (echoes, "c")] {
        let uri = format!("/api/games/{game}/gallery");
        let image = json!({ "hash": digit.repeat(64), "format": "png" });
        let image: GalleryImage = app.ok(Method::POST, &uri, image).await;
        let note = format!("/api/gallery/{}", image.id);
        let _: GalleryImage = app.ok(Method::PUT, &note, json!({ "note": digit })).await;
    }

    let anime: Anime = app
        .ok(Method::POST, "/api/anime", json!({ "title": "Mushishi" }))
        .await;
    let manga: Manga = app
        .ok(Method::POST, "/api/manga", json!({ "title": "Vagabond" }))
        .await;
    let comic: Comic = app
        .ok(Method::POST, "/api/comics", json!({ "title": "Saga" }))
        .await;
    let film: Film = app
        .ok(Method::POST, "/api/films", json!({ "title": "Matrix" }))
        .await;
    let series: Series = app
        .ok(Method::POST, "/api/series", json!({ "title": "Dark" }))
        .await;
    for (uri, digit) in [
        (format!("/api/series/{}/gallery", series.id), "a"),
        (format!("/api/films/{}/gallery", film.id), "b"),
        (format!("/api/comics/{}/gallery", comic.id), "c"),
        (format!("/api/manga/{}/gallery", manga.id), "d"),
        (format!("/api/anime/{}/gallery", anime.id), "e"),
        (format!("/api/anime/{}/gallery", anime.id), "f"),
    ] {
        let image = json!({ "hash": digit.repeat(64), "format": "webp" });
        let image: GalleryImage = app.ok(Method::POST, &uri, image).await;
        let note = format!("/api/gallery/{}", image.id);
        let _: GalleryImage = app.ok(Method::PUT, &note, json!({ "note": digit })).await;
    }

    let mut backup: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    assert_eq!((backup.games.len(), backup.finished.len()), (5, 5));
    assert_eq!(backup.up_next, queue);
    // Those of the games first, then of each kind of media, each in its order.
    let of_media: Vec<(GalleryOwner, &str)> = (backup.gallery[3..].iter())
        .map(|image| (image.owner, image.note.as_str()))
        .collect();
    assert_eq!(
        of_media,
        [
            (GalleryOwner::Anime(anime.id), "e"),
            (GalleryOwner::Anime(anime.id), "f"),
            (GalleryOwner::Manga(manga.id), "d"),
            (GalleryOwner::Comic(comic.id), "c"),
            (GalleryOwner::Film(film.id), "b"),
            (GalleryOwner::Series(series.id), "a"),
        ]
    );
    assert!(backup.gallery.iter().all(|image| !image.note.is_empty()));
    assert_eq!(backup.collections.len(), 1);
    assert_eq!(backup.collections[0].game_ids.len(), 2);
    assert_eq!(backup.hidden_platform_games.len(), 1);
    assert_eq!(backup.account_artwork.len(), 1);
    // What the API cannot set without more mocks.
    backup.games[0].time_to_beat = Some(TimeToBeat {
        source: TimeSource::Igdb,
        external_id: "7".into(),
        main: Some(36_000),
        extra: None,
        complete: Some(90_000),
        submissions: Some(12),
        fetched_at: "2026-05-01T12:00:00Z".parse().unwrap(),
    });
    let old_game = backup
        .platform_games
        .iter_mut()
        .find(|game| game.external_id == old)
        .unwrap();
    old_game.shared = true;
    old_game.unlinked = true;

    let other = TestApp::new().await;
    let leftover = other
        .create_game(json!({ "title": "Leftover", "status": "backlog" }))
        .await;
    let body = serde_json::to_string(&backup).unwrap();
    let (status, _) = other.send(Method::POST, "/api/restore", body.into()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let mut restored: Backup = other.ok(Method::GET, "/api/backup", Value::Null).await;
    restored.created_at = backup.created_at;
    assert_eq!(restored, backup);
    assert!(
        restored
            .games
            .iter()
            .all(|g| g.data.title != leftover.data.title)
    );

    // New rows get ids after the restored ones.
    let max_game = backup.games.iter().map(|game| game.id).max().unwrap();
    let max_entry = backup.finished.iter().map(|entry| entry.id).max().unwrap();
    let game = other.create_game(json!({ "title": "After" })).await;
    assert!(game.id > max_game);
    let entry: FinishedEntry = other
        .ok(Method::POST, "/api/finished", json!({ "game_id": game.id }))
        .await;
    assert!(entry.id > max_entry);
}

/// A backup and a catalogue as each released version wrote them, made by that version itself and
/// kept in `tests/fixtures/<tag>`: whatever changes later, they must still come back whole. A new
/// one is made when the shape of a backup or of the database changes, with [`write_fixture`].
const RELEASED: [(&str, &str, &str); 8] = [
    (
        "v0.17.0",
        include_str!("../fixtures/v0.17.0/backup.json"),
        include_str!("../fixtures/v0.17.0/catalogue.sql"),
    ),
    (
        "v0.18.0",
        include_str!("../fixtures/v0.18.0/backup.json"),
        include_str!("../fixtures/v0.18.0/catalogue.sql"),
    ),
    (
        "v0.26.0",
        include_str!("../fixtures/v0.26.0/backup.json"),
        include_str!("../fixtures/v0.26.0/catalogue.sql"),
    ),
    (
        "v0.27.0",
        include_str!("../fixtures/v0.27.0/backup.json"),
        include_str!("../fixtures/v0.27.0/catalogue.sql"),
    ),
    (
        "v0.30.1",
        include_str!("../fixtures/v0.30.1/backup.json"),
        include_str!("../fixtures/v0.30.1/catalogue.sql"),
    ),
    (
        "v0.35.0",
        include_str!("../fixtures/v0.35.0/backup.json"),
        include_str!("../fixtures/v0.35.0/catalogue.sql"),
    ),
    (
        "v0.39.0",
        include_str!("../fixtures/v0.39.0/backup.json"),
        include_str!("../fixtures/v0.39.0/catalogue.sql"),
    ),
    (
        "v0.40.0",
        include_str!("../fixtures/v0.40.0/backup.json"),
        include_str!("../fixtures/v0.40.0/catalogue.sql"),
    ),
];

/// What a backup of the seeded catalogue must bring back: its games and playthroughs, by id.
fn assert_same_catalogue(tag: &str, written: &Value, restored: &Library) {
    let titles = |games: &[Value]| -> Vec<(i64, String)> {
        games
            .iter()
            .map(|game| {
                (
                    game["id"].as_i64().unwrap(),
                    game["title"].as_str().unwrap().into(),
                )
            })
            .collect()
    };
    // By id: the library comes in its own order.
    let mut written_games = titles(written["games"].as_array().unwrap());
    written_games.sort();
    let mut restored_games: Vec<(i64, String)> = (restored.games.iter())
        .map(|game| (game.id, game.data.title.clone()))
        .collect();
    restored_games.sort();
    assert_eq!(restored_games, written_games, "{tag}: games");
    let mut written_finished: Vec<(i64, i64, String)> = (written["finished"].as_array().unwrap())
        .iter()
        .map(|entry| {
            (
                entry["id"].as_i64().unwrap(),
                entry["game_id"].as_i64().unwrap(),
                entry["finished_on"].as_str().unwrap_or_default().into(),
            )
        })
        .collect();
    let mut restored_finished: Vec<(i64, i64, String)> = (restored.finished.iter())
        .map(|entry| {
            let finished_on = entry.data.finished_on.map(|day| day.to_string());
            (
                entry.id,
                entry.data.game_id,
                finished_on.unwrap_or_default(),
            )
        })
        .collect();
    written_finished.sort();
    restored_finished.sort();
    assert_eq!(restored_finished, written_finished, "{tag}: playthroughs");
    for kind in [
        "anime",
        "manga",
        "comics",
        "films",
        "series",
        "collections",
        "gallery",
    ] {
        let written = written[kind].as_array().map_or(0, Vec::len);
        let restored = match kind {
            "anime" => restored.anime.len(),
            "manga" => restored.manga.len(),
            "comics" => restored.comics.len(),
            "films" => restored.films.len(),
            "series" => restored.series.len(),
            "gallery" => restored.gallery.len(),
            _ => restored.collections.len(),
        };
        assert_eq!(restored, written, "{tag}: {kind}");
    }
}

#[tokio::test]
async fn restores_the_backup_of_every_released_version() {
    for (tag, backup, _) in RELEASED {
        let written: Value = serde_json::from_str(backup).unwrap();
        let app = TestApp::with_credentials(Credentials::default()).await;
        let (status, body) = app
            .send(Method::POST, "/api/restore", backup.to_owned().into())
            .await;
        assert_eq!(
            status,
            StatusCode::NO_CONTENT,
            "{tag}: {}",
            String::from_utf8_lossy(&body)
        );
        assert_same_catalogue(tag, &written, &app.library().await);
    }
}

/// The migrations since each release open the catalogue it left, with nothing lost and every link
/// still whole.
#[tokio::test]
async fn opens_the_catalogue_of_every_released_version() {
    for (tag, backup, catalogue) in RELEASED {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("uroboros.db");
        let options = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true);
        let pool = sqlx::SqlitePool::connect_with(options).await.unwrap();
        sqlx::raw_sql(sqlx::AssertSqlSafe(catalogue.to_owned()))
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;

        let db = Db::open(&path)
            .await
            .unwrap_or_else(|error| panic!("{tag}: {error:#}"));
        let written: Value = serde_json::from_str(backup).unwrap();
        assert_same_catalogue(tag, &written, &db.library().await.unwrap());
        let pool = sqlx::SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new().filename(&path),
        )
        .await
        .unwrap();
        let broken: Vec<(String,)> =
            sqlx::query_as("SELECT \"table\" FROM pragma_foreign_key_check")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert!(broken.is_empty(), "{tag}: broken links in {broken:?}");
    }
}

/// Writes the fixtures of this version into `$FIXTURE_DIR`: `backup.json` and `catalogue.db`, which
/// goes in as text, `sqlite3 catalogue.db .dump > catalogue.sql`, since no database file is
/// committed. Run it when a backup or the database changes shape, and add the tag to [`RELEASED`]:
///
/// `FIXTURE_DIR=… cargo test -p uroboros-backend --test api write_fixture -- --ignored`
#[tokio::test]
#[ignore = "writes the fixtures of a release"]
async fn write_fixture() {
    let app = TestApp::new().await;
    app.seed().await;
    let library = app.library().await;
    let collection: Collection = app
        .ok(
            Method::POST,
            "/api/collections",
            json!({ "name": "Favoritos" }),
        )
        .await;
    for game in library.games.iter().take(2) {
        let _: Collection = app
            .ok(
                Method::PUT,
                &format!("/api/collections/{}/games/{}", collection.id, game.id),
                Value::Null,
            )
            .await;
    }
    let anime: Anime = app
        .ok(
            Method::POST,
            "/api/anime",
            json!({ "title": "Cowboy Bebop", "format": "tv", "episodes": 26 }),
        )
        .await;
    let _: WatchEntry = app
        .ok(
            Method::POST,
            "/api/watched",
            json!({ "anime_id": anime.id, "finished_on": "2026-04-02", "rating": 10 }),
        )
        .await;
    let manga: Manga = app
        .ok(Method::POST, "/api/manga", json!({ "title": "Yotsuba&!" }))
        .await;
    let _: ReadEntry = app
        .ok(
            Method::POST,
            "/api/read",
            json!({ "manga_id": manga.id, "finished_on": "2026-05-01" }),
        )
        .await;
    let comic: Comic = app
        .ok(
            Method::POST,
            "/api/comics",
            json!({ "title": "Watchmen", "issues": 12 }),
        )
        .await;
    let _: ComicReadEntry = app
        .ok(
            Method::POST,
            "/api/comic-reads",
            json!({ "comic_id": comic.id, "finished_on": "2026-06-01", "rating": 9 }),
        )
        .await;
    let film: Film = app
        .ok(
            Method::POST,
            "/api/films",
            json!({ "title": "Matrix", "minutes": 136 }),
        )
        .await;
    let _: FilmWatchEntry = app
        .ok(
            Method::POST,
            "/api/film-watches",
            json!({ "film_id": film.id, "finished_on": "2026-07-02", "rating": 8 }),
        )
        .await;
    let series: Series = app
        .ok(
            Method::POST,
            "/api/series",
            json!({ "title": "Breaking Bad", "episodes": 62, "seasons": [7, 13, 13, 13, 16] }),
        )
        .await;
    let _: SeriesWatchEntry = app
        .ok(
            Method::POST,
            "/api/series-watches",
            json!({ "series_id": series.id, "finished_on": "2026-07-01", "rating": 10 }),
        )
        .await;
    for (owner, digit) in [
        (GalleryOwner::Game(library.games[0].id), "a"),
        (GalleryOwner::Anime(anime.id), "b"),
        (GalleryOwner::Manga(manga.id), "c"),
        (GalleryOwner::Comic(comic.id), "d"),
        (GalleryOwner::Film(film.id), "e"),
        (GalleryOwner::Series(series.id), "f"),
    ] {
        let _: GalleryImage = app
            .ok(
                Method::POST,
                &format!("/api/{}", owner.route()),
                json!({ "hash": digit.repeat(64), "format": "png" }),
            )
            .await;
    }

    let backup: Value = app.ok(Method::GET, "/api/backup", Value::Null).await;
    let out = PathBuf::from(std::env::var("FIXTURE_DIR").expect("FIXTURE_DIR"));
    std::fs::write(
        out.join("backup.json"),
        serde_json::to_string_pretty(&backup).unwrap(),
    )
    .unwrap();
    let file = Backend::open(&out.join("catalogue.db"), &ProviderSettings::default())
        .await
        .unwrap();
    let request = Request::builder()
        .method(Method::POST)
        .uri("/api/restore")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(backup.to_string()))
        .unwrap();
    let (status, body) = file.call(request).await;
    assert!(
        status.is_success(),
        "{status} {}",
        String::from_utf8_lossy(&body)
    );
}

/// Backups of the app that still read JAST Store and measured sessions restore without them.
#[tokio::test]
async fn restores_an_older_backup_without_what_the_app_no_longer_keeps() {
    let app = TestApp::new().await;
    app.seed().await;
    let backup: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    let game_id = backup.games[0].id;
    let mut older = serde_json::to_value(&backup).unwrap();
    let mut jast = serde_json::to_value(PlatformGame::new(
        Platform::Steam,
        "79".into(),
        "Lighthouse of Glass".into(),
    ))
    .unwrap();
    jast["platform"] = json!("jast");
    jast["game_id"] = json!(game_id);
    jast["is_addition"] = json!(false);
    older["platform_games"].as_array_mut().unwrap().push(jast);
    older["hidden_platform_games"] = json!([
        { "platform": "jast", "external_id": "80", "hidden_at": "2026-11-20T19:00:00Z" }
    ]);
    older["account_artwork"] = json!([
        { "platform": "jast", "external_id": "79", "cover_url": "https://cdn/cover.png" }
    ]);
    older["play_sessions"] = json!([{ "id": 1, "game_id": game_id,
        "started_at": "2026-11-20T19:00:00Z", "ended_at": "2026-11-20T20:10:00Z" }]);

    let other = TestApp::new().await;
    let (status, _) = other
        .send(Method::POST, "/api/restore", older.to_string().into())
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let mut restored: Backup = other.ok(Method::GET, "/api/backup", Value::Null).await;
    restored.created_at = backup.created_at;
    assert_eq!(restored, backup);

    // Any other account it does not know is still a broken backup.
    let mut unknown = serde_json::to_value(&backup).unwrap();
    unknown["hidden_platform_games"] = json!([
        { "platform": "gog", "external_id": "1", "hidden_at": "2026-11-20T19:00:00Z" }
    ]);
    let (status, _) = other
        .send(Method::POST, "/api/restore", unknown.to_string().into())
        .await;
    assert!(status.is_client_error());
}

/// What the desktop adds to a backup, its profile and settings, is its own: the catalogue restores
/// the same with it, and the backend never hands it back.
#[tokio::test]
async fn restores_a_backup_with_the_settings_of_the_desktop() {
    let app = TestApp::new().await;
    app.seed().await;
    let backup: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    assert!(backup.desktop.is_none());
    let mut complete = serde_json::to_value(&backup).unwrap();
    complete["desktop"] = json!({ "theme": "purple", "profiles": [{ "name": "Alex" }] });

    let other = TestApp::new().await;
    let (status, _) = other
        .send(Method::POST, "/api/restore", complete.to_string().into())
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let mut restored: Backup = other.ok(Method::GET, "/api/backup", Value::Null).await;
    restored.created_at = backup.created_at;
    assert_eq!(restored, backup);
}

#[tokio::test]
async fn rejects_a_broken_backup_and_keeps_the_catalogue() {
    let app = TestApp::new().await;
    app.seed().await;
    let backup: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;

    let mut newer = backup.clone();
    newer.version += 1;
    let mut orphan = backup.clone();
    orphan.finished[0].data.game_id = 999_999;
    let mut wrong_playthrough = backup.clone();
    let mut account = PlatformGame::new(Platform::Steam, "10".into(), "Control".into());
    account.game_id = Some(backup.games[0].id);
    account.finished_id = backup
        .finished
        .iter()
        .find(|entry| entry.data.game_id != backup.games[0].id)
        .map(|entry| entry.id);
    wrong_playthrough.platform_games.push(account);
    let mut empty_title = backup.clone();
    empty_title.games[0].data.title = " ".into();
    let collection = |name: &str, game_ids: Vec<i64>| Collection {
        id: 1,
        name: name.into(),
        game_ids,
        created_at: backup.created_at,
        tiers: Default::default(),
    };
    let mut lost_game = backup.clone();
    lost_game.collections = vec![collection("Exclusivos", vec![999_999])];
    let mut same_names = backup.clone();
    same_names.collections = vec![collection("Exclusivos", vec![]), {
        let mut other = collection("EXCLUSIVOS", vec![]);
        other.id = 2;
        other
    }];

    let mut queued_twice = backup.clone();
    queued_twice.up_next = vec![backup.games[0].id, backup.games[0].id];
    let mut queued_missing = backup.clone();
    queued_missing.up_next = vec![999_999];
    let image = |owner: GalleryOwner, hash: String| GalleryImage {
        id: 1,
        owner,
        hash,
        format: "png".into(),
        added_at: backup.created_at,
        note: String::new(),
    };
    let mut image_without_game = backup.clone();
    image_without_game.gallery = vec![image(GalleryOwner::Game(999_999), "a".repeat(64))];
    let mut image_without_anime = backup.clone();
    image_without_anime.gallery = vec![image(
        GalleryOwner::Anime(backup.games[0].id),
        "a".repeat(64),
    )];
    let mut image_without_file = backup.clone();
    image_without_file.gallery = vec![image(
        GalleryOwner::Game(backup.games[0].id),
        "../secrets".into(),
    )];

    for broken in [
        newer,
        orphan,
        wrong_playthrough,
        empty_title,
        lost_game,
        same_names,
        queued_twice,
        queued_missing,
        image_without_game,
        image_without_anime,
        image_without_file,
    ] {
        let body = serde_json::to_string(&broken).unwrap();
        let (status, bytes) = app.send(Method::POST, "/api/restore", body.into()).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            String::from_utf8_lossy(&bytes)
        );
    }
    let (status, _) = app
        .send(Method::POST, "/api/restore", "{\"games\": []}".into())
        .await;
    assert!(status.is_client_error());

    let mut after: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    after.created_at = backup.created_at;
    assert_eq!(after, backup);
}
