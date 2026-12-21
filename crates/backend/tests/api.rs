//! End-to-end tests of the API, against mocked providers and a SQLite database in memory.

use std::{
    collections::HashMap,
    io::{Cursor, Write as _},
    path::PathBuf,
};

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use uroboros_backend::{
    Backend,
    config::{
        Credentials, IgdbCredentials, PlayStationCredentials, ProviderSettings, SteamCredentials,
        VndbAccount,
    },
    db::Db,
    integrations::Endpoints,
    routes::{AppState, Providers},
    sync::{self, BoxPhase},
};
use uroboros_shared::{
    AccountFriends, AccountList, AccountProfile, AchievementReport, Anime, AnimeFormat,
    AnimeResult, AnimeSeason, AnimeStatus, Artwork, ArtworkGame, Backup, BoxArt, Collection,
    DatePrecision, FinishedEntry, FoundOffer, FriendOwner, FriendsProblem, GalleryImage, Game,
    GameLink, GameStatus, IntegrationStatus, Library, LogoPlace, LogoPosition, MalStats, Manga,
    MangaFormat, MangaResult, MangaStatus, MatchReport, MediaSource, NewsItem, NewsKind, PageArt,
    Platform, PlatformGame, PlayStationOffer, PlusTier, Presence, PricePoint, ReadEntry,
    RemovedGame, SearchResult, Service, ServiceHealth, Showcase, StorePrice, SyncReport,
    TimeSource, TimeToBeat, Translation, TrophyGrade, WatchEntry,
};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{
        body_partial_json, body_string_contains, header as has_header, method, path, query_param,
        query_param_contains,
    },
};

use zip::{ZipWriter, write::SimpleFileOptions};

struct TestApp {
    backend: Backend,
    state: AppState,
    providers: MockServer,
}

impl TestApp {
    async fn new() -> Self {
        Self::with_credentials(Credentials {
            igdb: Some(IgdbCredentials {
                client_id: "id".into(),
                client_secret: "secret".into(),
            }),
            vndb: Some(VndbAccount {
                user: "Reader".into(),
                token: Some("vndb-token".into()),
            }),
            steam: Some(SteamCredentials {
                api_key: "steam-key".into(),
                steam_id: "76561190000000001".into(),
            }),
            playstation: Some(PlayStationCredentials {
                npsso: "npsso-value".into(),
                locale: "pt-BR".into(),
            }),
            steamgriddb_key: Some("sgdb-key".into()),
            rawg_key: Some("rawg-key".into()),
            deepl_key: Some("deepl-key:fx".into()),
            mal_client_id: Some("mal-client".into()),
            steam_country: None,
        })
        .await
    }

    async fn with_credentials(credentials: Credentials) -> Self {
        let providers = MockServer::start().await;
        let backend = Backend::new(
            Db::temporary().await.unwrap(),
            Providers::new(credentials, Endpoints::all_at(&providers.uri())).unwrap(),
        );
        Self {
            state: backend.state().clone(),
            backend,
            providers,
        }
    }

    async fn send(&self, method: Method, uri: &str, body: Body) -> (StatusCode, Vec<u8>) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json")
            .body(body)
            .unwrap();
        let (status, bytes) = self.backend.call(request).await;
        (status, bytes.to_vec())
    }

    async fn ok<T: DeserializeOwned>(&self, method: Method, uri: &str, body: Value) -> T {
        let (status, bytes) = self.send(method, uri, Body::from(body.to_string())).await;
        assert!(
            status.is_success(),
            "{uri}: {status} {}",
            String::from_utf8_lossy(&bytes)
        );
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn library(&self) -> Library {
        self.ok(Method::GET, "/api/library", Value::Null).await
    }

    /// A small catalogue: one game being played, one finished twice and a few finished once.
    async fn seed(&self) {
        let space: Game = self
            .ok(
                Method::POST,
                "/api/games",
                json!({ "title": "Space Courier", "status": "playing", "platform": "PC",
                        "started_on": "2026-03-10" }),
            )
            .await;
        assert_eq!(space.data.status, Some(GameStatus::Playing));
        let playthroughs = [
            (
                "Iron Lighthouse",
                "PS5",
                Some("2026-02-01"),
                "2026-02-09",
                "Final A, com a DLC",
            ),
            ("Echoes of Dust", "PC", Some("2026-01-05"), "2026-01-12", ""),
            (
                "Echoes of Dust",
                "PS4",
                Some("2019-06-02"),
                "2019-06-20",
                "Primeira vez",
            ),
            ("Backwards Clock", "PC", None, "2023-05-05", ""),
            ("幽霊の家", "PC", Some("2025-06-08"), "2025-06-08", ""),
        ];
        let mut games: HashMap<&str, i64> = HashMap::new();
        for (title, platform, started_on, finished_on, notes) in playthroughs {
            let game_id = match games.get(title) {
                Some(id) => *id,
                None => {
                    let game: Game = self
                        .ok(
                            Method::POST,
                            "/api/games",
                            json!({ "title": title, "platform": platform }),
                        )
                        .await;
                    games.insert(title, game.id);
                    game.id
                }
            };
            let _: FinishedEntry = self
                .ok(
                    Method::POST,
                    "/api/finished",
                    json!({ "game_id": game_id, "started_on": started_on,
                            "finished_on": finished_on, "platform": platform, "notes": notes }),
                )
                .await;
        }
    }

    async fn mock(&self, verb: &str, at: &str, reply: Value) {
        Mock::given(method(verb))
            .and(path(at))
            .respond_with(ResponseTemplate::new(200).set_body_json(reply))
            .mount(&self.providers)
            .await;
    }

    async fn mock_steam(&self, owned: Value, wishlist: Value) {
        for (endpoint, reply) in [
            (
                "/steam_api/IPlayerService/GetOwnedGames/v1/",
                json!({ "response": { "games": owned } }),
            ),
            (
                "/steam_api/IWishlistService/GetWishlist/v1/",
                json!({ "response": wishlist }),
            ),
        ] {
            Mock::given(method("GET"))
                .and(path(endpoint))
                .and(query_param("key", "steam-key"))
                .and(query_param("steamid", "76561190000000001"))
                .respond_with(ResponseTemplate::new(200).set_body_json(reply))
                .mount(&self.providers)
                .await;
        }
    }

    async fn mock_vndb_list(&self) {
        self.mock(
            "GET",
            "/vndb/user",
            json!({ "Reader": { "id": "u2", "username": "Reader" } }),
        )
        .await;
        let entry = |id: &str, title: &str, label: i64| {
            json!({ "id": id, "vote": null, "added": 1700000000, "started": null,
                    "finished": null, "labels": [{ "id": label }, { "id": 12 }],
                    "vn": { "title": title, "image": null } })
        };
        let mut finished = entry("v1", "Echoes of Dust", 2);
        finished["vote"] = json!(85);
        finished["started"] = json!("2020-01-01");
        finished["finished"] = json!("2020-01-09");
        for (page, results, more) in [
            (1, vec![finished, entry("v2", "Wanted", 5)], true),
            (
                2,
                vec![entry("v3", "Hidden", 6), entry("v4", "Reading", 1)],
                false,
            ),
        ] {
            Mock::given(method("POST"))
                .and(path("/vndb/ulist"))
                .and(has_header("authorization", "Token vndb-token"))
                .and(body_partial_json(json!({ "user": "u2", "page": page })))
                .respond_with(
                    ResponseTemplate::new(200)
                        .set_body_json(json!({ "results": results, "more": more })),
                )
                .mount(&self.providers)
                .await;
        }
    }

    async fn mock_psn(&self) {
        Mock::given(method("GET"))
            .and(path("/psn_auth/authorize"))
            .and(has_header("cookie", "npsso=npsso-value"))
            .respond_with(ResponseTemplate::new(302).insert_header(
                "location",
                "com.scee.psxandroid.scecompcall://redirect/?code=v3.code&cid=x",
            ))
            .mount(&self.providers)
            .await;
        Mock::given(method("POST"))
            .and(path("/psn_auth/token"))
            .and(body_string_contains("code=v3.code"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(json!({ "access_token": "jwt" })),
            )
            .mount(&self.providers)
            .await;
        self.mock(
            "GET",
            "/psn_api/gamelist/v2/users/me/titles",
            json!({ "titles": [{
                "titleId": "PPSA1", "name": "ASTRO BOT", "localizedName": "ASTRO BOT",
                "imageUrl": "https://image.example/astro.png", "category": "ps5_native_game",
                "playDuration": "PT20H30M1S", "lastPlayedDateTime": "2026-06-20T10:00:00Z"
            }]}),
        )
        .await;
        self.mock(
            "GET",
            "/psn_api/trophy/v1/users/me/trophyTitles",
            json!({ "trophyTitles": [
                { "npCommunicationId": "N1", "trophyTitleName": "Astro Bot",
                  "trophyTitlePlatform": "PS5", "progress": 100 },
                { "npCommunicationId": "N2", "trophyTitleName": "Old Game",
                  "trophyTitlePlatform": "PS3", "progress": 12 }
            ]}),
        )
        .await;
    }
}

#[tokio::test]
async fn saved_settings_take_effect_without_a_restart() {
    let app = TestApp::with_credentials(Credentials::default()).await;
    let status: IntegrationStatus = app.ok(Method::GET, "/api/integrations", Value::Null).await;
    assert!(!status.igdb && !status.steam);

    let mut settings = ProviderSettings::default();
    settings.igdb.client_id = "id".into();
    settings.igdb.client_secret = "secret".into();
    // Half of the Steam settings is not enough to sync.
    settings.steam.api_key = "steam-key".into();
    app.backend.reconfigure(&settings).unwrap();
    let status: IntegrationStatus = app.ok(Method::GET, "/api/integrations", Value::Null).await;
    assert!(status.igdb && !status.steam);

    app.backend
        .reconfigure(&ProviderSettings::default())
        .unwrap();
    let (status, _) = app
        .send(
            Method::POST,
            "/api/platform-games/sync/steam",
            Body::empty(),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn finishing_is_explicit_and_editable() {
    let app = TestApp::new().await;
    let game: Game = app
        .ok(
            Method::POST,
            "/api/games",
            json!({ "title": " Stray ", "status": "playing", "started_on": "2026-01-01" }),
        )
        .await;
    assert_eq!(game.data.title, "Stray");
    assert!(app.library().await.finished.is_empty());

    let entry: FinishedEntry = app
        .ok(
            Method::POST,
            "/api/finished",
            json!({ "game_id": game.id, "finished_on": "2026-01-05", "rating": 9 }),
        )
        .await;
    let library = app.library().await;
    assert_eq!(library.finished, std::slice::from_ref(&entry));
    assert_eq!(library.games[0].data.status, None);

    let uri = format!("/api/finished/{}", entry.id);
    let edited: FinishedEntry = app
        .ok(
            Method::PUT,
            &uri,
            json!({ "game_id": game.id, "finished_on": "2026-01-06" }),
        )
        .await;
    assert_eq!(edited.data.rating, None);

    let (status, _) = app.send(Method::DELETE, &uri, Body::empty()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let library = app.library().await;
    assert!(library.finished.is_empty());
    assert_eq!(library.games.len(), 1);
}

#[tokio::test]
async fn rejects_invalid_input() {
    let app = TestApp::new().await;
    let game: Game = app
        .ok(Method::POST, "/api/games", json!({ "title": "Game" }))
        .await;
    let cases = [
        ("/api/games", json!({ "title": "  " })),
        (
            "/api/games",
            json!({ "title": "x", "cover_url": "file:///c:/x" }),
        ),
        (
            "/api/finished",
            json!({ "game_id": game.id, "started_on": "2026-02-01", "finished_on": "2026-01-01" }),
        ),
        ("/api/finished", json!({ "game_id": game.id, "rating": 11 })),
    ];
    for (uri, body) in cases {
        let (status, _) = app
            .send(Method::POST, uri, Body::from(body.to_string()))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    let (status, _) = app
        .send(
            Method::POST,
            "/api/finished",
            Body::from(json!({ "game_id": 999 }).to_string()),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Domain rule 1: nothing automatic may touch the finished list.
#[tokio::test]
async fn syncs_and_matching_never_touch_finished_games() {
    let app = TestApp::new().await;
    app.seed().await;
    let before = app.library().await;

    app.mock_steam(
        json!([{ "appid": 1332010, "name": "Echoes of Dust", "playtime_forever": 420 }]),
        json!({}),
    )
    .await;
    app.mock_psn().await;
    app.mock_vndb_list().await;
    app.mock(
        "POST",
        "/twitch/token",
        json!({ "access_token": "t", "expires_in": 3600 }),
    )
    .await;
    app.mock(
        "POST",
        "/igdb/games",
        json!([{ "id": 7, "name": "Echoes of Dust", "cover": { "image_id": "co1" },
                 "artworks": [{ "image_id": "poster", "width": 1500, "height": 2000 },
                              { "image_id": "banner", "width": 3840, "height": 2160 }] }]),
    )
    .await;

    for platform in ["steam", "playstation", "vndb"] {
        let uri = format!("/api/platform-games/sync/{platform}");
        let _: Value = app.ok(Method::POST, &uri, Value::Null).await;
    }
    let echoes = before
        .games
        .iter()
        .find(|game| game.data.title == "Echoes of Dust")
        .unwrap();
    let uri = format!("/api/games/{}/match", echoes.id);
    let matched: MatchReport = app.ok(Method::POST, &uri, Value::Null).await;
    let matched = matched.game.unwrap().data;
    assert_eq!(matched.igdb_id, Some(7));
    assert!(matched.hero_url.unwrap().ends_with("/banner.jpg"));

    let after = app.library().await;
    assert_eq!(after.finished, before.finished);
    assert_eq!(after.games.len(), before.games.len());
    assert_eq!(after.platform_games.len(), 6);
}

#[tokio::test]
async fn scheduled_sync_reads_every_account_and_ignores_empty_ones() {
    let app = TestApp::new().await;
    app.seed().await;
    let before = app.library().await;
    app.mock_steam(
        json!([{ "appid": 1332010, "name": "Echoes of Dust", "playtime_forever": 420 }]),
        json!({}),
    )
    .await;
    app.mock_psn().await;
    app.mock_vndb_list().await;
    sync::all(&app.state).await;
    let synced = app.library().await;
    assert_eq!(synced.platform_games.len(), 6);
    assert_eq!(synced.finished, before.finished);
    assert_eq!(synced.games, before.games);

    // Steam answers with an empty account and the others do not answer at all.
    app.providers.reset().await;
    app.mock_steam(json!([]), json!({})).await;
    sync::all(&app.state).await;
    assert_eq!(app.library().await.platform_games, synced.platform_games);
}

#[tokio::test]
async fn an_expired_playstation_sign_in_is_reported_until_it_works_again() {
    let app = TestApp::new().await;
    let expired = async || {
        let status: IntegrationStatus = app.ok(Method::GET, "/api/integrations", Value::Null).await;
        status.playstation_expired
    };
    let refuse = ResponseTemplate::new(302).insert_header(
        "location",
        "com.scee.psxandroid.scecompcall://redirect/?error=login_required&error_code=4165",
    );
    assert!(!expired().await);

    // An outage says nothing about the cookie.
    sync::all(&app.state).await;
    assert!(!expired().await);

    Mock::given(path("/psn_auth/authorize"))
        .respond_with(refuse)
        .mount(&app.providers)
        .await;
    sync::all(&app.state).await;
    assert!(expired().await);

    app.providers.reset().await;
    app.mock_psn().await;
    sync::all(&app.state).await;
    assert!(!expired().await);
}

#[tokio::test]
async fn playstation_merges_play_time_and_trophies() {
    let app = TestApp::new().await;
    app.mock_psn().await;
    let _: Value = app
        .ok(
            Method::POST,
            "/api/platform-games/sync/playstation",
            Value::Null,
        )
        .await;
    let games = app.library().await.platform_games;
    let astro = games.iter().find(|g| g.name == "ASTRO BOT").unwrap();
    assert_eq!(astro.playtime_minutes, 20 * 60 + 30);
    assert_eq!(astro.trophy_progress, Some(100));
    assert_eq!(astro.system.as_deref(), Some("PS5"));
    let old = games.iter().find(|g| g.name == "Old Game").unwrap();
    assert_eq!(old.system.as_deref(), Some("PS3"));
}

#[tokio::test]
async fn adding_a_platform_game_links_it_and_survives_a_sync() {
    let app = TestApp::new().await;
    app.mock_steam(json!([{ "appid": 10, "name": "Control" }]), json!({}))
        .await;
    app.mock(
        "GET",
        "/steam_api/IStoreBrowseService/GetItems/v1",
        json!({ "response": { "store_items": [{
            "appid": 10, "name": "Control",
            "assets": { "asset_url_format": "steam/apps/10/${FILENAME}?t=1",
                        "library_capsule": "library_600x900.jpg" },
            "release": { "steam_release_date": 1598486400, "original_release_date": 1566864000 }
        }]}}),
    )
    .await;
    let sync = "/api/platform-games/sync/steam";
    let _: Value = app.ok(Method::POST, sync, Value::Null).await;
    assert!(app.library().await.games.is_empty());

    let game: Game = app
        .ok(
            Method::POST,
            "/api/platform-games/add",
            json!({ "platform": "steam", "external_id": "10", "status": "backlog" }),
        )
        .await;
    assert_eq!(game.data.steam_app_id, Some(10));
    assert_eq!(game.data.status, Some(GameStatus::Backlog));
    assert!(
        game.data
            .cover_url
            .unwrap()
            .ends_with("/steam/apps/10/library_600x900.jpg?t=1")
    );
    assert_eq!(game.data.release_date.unwrap().to_string(), "2019-08-27");

    let _: Value = app.ok(Method::POST, sync, Value::Null).await;
    assert_eq!(app.library().await.platform_games[0].game_id, Some(game.id));
}

#[tokio::test]
async fn account_games_link_to_playthroughs_and_links_survive_syncs() {
    let app = TestApp::new().await;
    app.seed().await;
    let before = app.library().await;
    let game = |title: &str| {
        let found = before.games.iter().find(|game| game.data.title == title);
        found.unwrap().id
    };
    let (ghosts, echoes) = (game("幽霊の家"), game("Echoes of Dust"));
    let entries = |id| before.finished.iter().filter(move |e| e.data.game_id == id);

    app.mock(
        "GET",
        "/vndb/user",
        json!({ "Reader": { "id": "u2", "username": "Reader" } }),
    )
    .await;
    let finished = |id: &str, title: &str, original: &str| {
        json!({ "id": id, "vote": null, "added": 1700000000, "started": null, "finished": null,
                "labels": [{ "id": 2 }],
                "vn": { "title": title, "titles": [{ "title": original, "latin": null }],
                        "image": null } })
    };
    app.mock(
        "POST",
        "/vndb/ulist",
        json!({ "more": false, "results": [
            finished("v10", "Yuurei no Ie", "幽霊の家"),
            finished("v11", "Echoes of Dust", "Echoes of Dust"),
            finished("v12", "Never Played", "Never Played"),
        ]}),
    )
    .await;
    let sync = async || {
        let uri = "/api/platform-games/sync/vndb";
        let _: Value = app.ok(Method::POST, uri, Value::Null).await;
        let found = app.library().await.platform_games;
        ["v10", "v11", "v12"].map(|id| {
            let item = found.iter().find(|item| item.external_id == id).unwrap();
            (item.game_id, item.finished_id)
        })
    };
    let only = entries(ghosts).next().unwrap().id;
    assert_eq!(
        sync().await,
        [
            (Some(ghosts), Some(only)),
            // Finished twice, so the user has to say which time this was.
            (Some(echoes), None),
            (None, None),
        ]
    );

    let link = "/api/platform-games/link";
    let body = |id: &str, game: Option<i64>, finished: Option<i64>| json!({ "platform": "vndb", "external_id": id, "game_id": game, "finished_id": finished });
    let wrong = body("v11", Some(echoes), Some(only)).to_string();
    let (status, _) = app.send(Method::PUT, link, wrong.into()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let first_time = entries(echoes).next_back().unwrap().id;
    let _: Value = app
        .ok(
            Method::PUT,
            link,
            body("v11", Some(echoes), Some(first_time)),
        )
        .await;
    let _: Value = app.ok(Method::PUT, link, body("v10", None, None)).await;
    assert_eq!(
        sync().await,
        [(None, None), (Some(echoes), Some(first_time)), (None, None)]
    );

    let uri = format!("/api/finished/{first_time}");
    app.send(Method::DELETE, &uri, Body::empty()).await;
    assert_eq!(sync().await[1], (Some(echoes), None));
    assert_eq!(
        app.library().await.finished.len(),
        before.finished.len() - 1
    );
}

#[tokio::test]
async fn reads_the_vndb_list_with_progress_dates_and_votes() {
    let app = TestApp::new().await;
    app.mock_vndb_list().await;
    let sync = "/api/platform-games/sync/vndb";
    let _: Value = app.ok(Method::POST, sync, Value::Null).await;
    let library = app.library().await;
    let find = |id: &str| library.platform_games.iter().find(|g| g.external_id == id);

    let finished = find("v1").unwrap();
    assert_eq!(finished.list, AccountList::Finished);
    assert_eq!(finished.rating, Some(9));
    assert_eq!(finished.finished_on.unwrap().to_string(), "2020-01-09");
    assert_eq!(find("v2").unwrap().list, AccountList::Wishlist);
    assert_eq!(find("v4").unwrap().list, AccountList::Playing);
    assert!(find("v3").is_none(), "blacklisted");
    assert!(library.games.is_empty());

    app.mock(
        "POST",
        "/vndb/vn",
        json!({ "results": [{ "id": "v2", "title": "Wanted", "description": "About" }] }),
    )
    .await;
    let game: Game = app
        .ok(
            Method::POST,
            "/api/platform-games/add",
            json!({ "platform": "vndb", "external_id": "v2", "status": "wishlist" }),
        )
        .await;
    assert_eq!(game.data.vndb_id.as_deref(), Some("v2"));
    assert_eq!(game.data.summary.as_deref(), Some("About"));
    assert_eq!(game.data.status, Some(GameStatus::Wishlist));
}

#[tokio::test]
async fn reads_the_steam_wishlist_without_owned_games() {
    let app = TestApp::new().await;
    app.mock_steam(
        json!([{ "appid": 10, "name": "Owned" }]),
        json!({ "items": [
            { "appid": 10, "date_added": 1700000000 },
            { "appid": 20, "date_added": 1700000000 }
        ]}),
    )
    .await;
    app.mock(
        "GET",
        "/steam_api/IStoreBrowseService/GetItems/v1",
        json!({ "response": { "store_items": [
            { "appid": 10, "name": "Owned" },
            { "appid": 20, "name": "Wanted", "assets": {
                "asset_url_format": "steam/apps/20/${FILENAME}", "header": "abc/header.jpg" } }
        ]}}),
    )
    .await;
    let sync = "/api/platform-games/sync/steam";
    let _: Value = app.ok(Method::POST, sync, Value::Null).await;
    let games = app.library().await.platform_games;
    assert_eq!(games.len(), 2);
    let wanted = games.iter().find(|g| g.external_id == "20").unwrap();
    assert_eq!(
        (wanted.name.as_str(), wanted.list),
        ("Wanted", AccountList::Wishlist)
    );
    let image = wanted.image_url.as_deref().unwrap();
    assert!(image.ends_with("/steam/apps/20/abc/header.jpg"));
    assert!(wanted.added_at.is_some());
    let owned = games.iter().find(|g| g.external_id == "10").unwrap();
    assert_eq!(owned.list, AccountList::Library);

    app.providers.reset().await;
    app.mock_steam(json!([{ "appid": 10, "name": "Owned" }]), json!({}))
        .await;
    let report: SyncReport = app.ok(Method::POST, sync, Value::Null).await;
    assert!(report.wishlist_error.is_some());
    assert!(
        app.library()
            .await
            .platform_games
            .iter()
            .any(|game| { game.external_id == "20" && game.list == AccountList::Wishlist })
    );
}

#[tokio::test]
async fn wished_games_keep_only_as_much_of_the_release_date_as_the_store_shows() {
    let app = TestApp::new().await;
    app.mock_steam(
        json!([]),
        json!({ "items": [
            { "appid": 1 }, { "appid": 2 }, { "appid": 3 }, { "appid": 4 }, { "appid": 5 }
        ]}),
    )
    .await;
    // 2027-05-20 and 2026-03-01, in seconds.
    let (may, march) = (1_810_771_200, 1_772_323_200);
    app.mock(
        "GET",
        "/steam_api/IStoreBrowseService/GetItems/v1",
        json!({ "response": { "store_items": [
            { "appid": 1, "name": "Out", "release": { "steam_release_date": march } },
            { "appid": 2, "name": "Quarter", "release": { "steam_release_date": may,
                "is_coming_soon": true, "coming_soon_display": "date_quarter" } },
            { "appid": 3, "name": "Day", "release": { "steam_release_date": may,
                "is_coming_soon": true, "coming_soon_display": "date_full" } },
            { "appid": 4, "name": "Someday", "release": { "steam_release_date": may,
                "is_coming_soon": true, "coming_soon_display": "text_tba" } },
            { "appid": 5, "name": "Unknown" }
        ]}}),
    )
    .await;
    let _: Value = app
        .ok(Method::POST, "/api/platform-games/sync/steam", Value::Null)
        .await;

    Mock::given(method("GET"))
        .and(path("/vndb/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "Reader": { "id": "u2" } })))
        .mount(&app.providers)
        .await;
    let entry = |id: &str, released: Value| {
        json!({ "id": id, "vote": null, "added": 1700000000, "started": null, "finished": null,
                "labels": [{ "id": 5 }], "vn": { "title": id, "image": null, "released": released } })
    };
    Mock::given(method("POST"))
        .and(path("/vndb/ulist"))
        .and(body_string_contains("vn.released"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "results": [
            entry("v1", json!("2027-03")),
            entry("v2", json!("2028")),
            entry("v3", json!("TBA")),
            entry("v4", Value::Null),
        ], "more": false })),
        )
        .mount(&app.providers)
        .await;
    let _: Value = app
        .ok(Method::POST, "/api/platform-games/sync/vndb", Value::Null)
        .await;

    let games = app.library().await.platform_games;
    let release = |id: &str| {
        let game = games.iter().find(|game| game.external_id == id).unwrap();
        game.release
            .map(|release| (release.date.map(|date| date.to_string()), release.precision))
    };
    let on = |date: &str, precision| Some((Some(date.to_owned()), precision));
    assert_eq!(release("1"), on("2026-03-01", DatePrecision::Day));
    assert_eq!(release("2"), on("2027-04-01", DatePrecision::Quarter));
    assert_eq!(release("3"), on("2027-05-20", DatePrecision::Day));
    assert_eq!(release("4"), Some((None, DatePrecision::Day)));
    assert_eq!(release("5"), None);
    assert_eq!(release("v1"), on("2027-03-01", DatePrecision::Month));
    assert_eq!(release("v2"), on("2028-01-01", DatePrecision::Year));
    assert_eq!(release("v3"), Some((None, DatePrecision::Day)));
    assert_eq!(release("v4"), None);
}

#[tokio::test]
async fn reads_the_playstation_wishlist_and_keeps_it_when_the_store_fails() {
    let app = TestApp::new().await;
    app.mock_psn().await;
    let sync = "/api/platform-games/sync/playstation";
    // Nothing answers for the store yet.
    let report: SyncReport = app.ok(Method::POST, sync, Value::Null).await;
    assert!(report.wishlist_error.is_some());
    let played = report.total;
    assert!(played > 0, "played games survive a wishlist failure");

    let store = |operation: &str, times: u64, body: Value| {
        Mock::given(method("GET"))
            .and(path("/psn_store/op"))
            .and(query_param("operationName", operation))
            .and(has_header("authorization", "Bearer jwt"))
            .and(has_header("x-psn-store-locale-override", "pt-BR"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .up_to_n_times(times)
            .mount(&app.providers)
    };
    store(
        "wcaRetrieveWishlist",
        1,
        json!({ "data": { "storeWishlist": [
            { "id": "UP1-PPSA2_00-WANTED" }, { "id": "10001" }
        ]}}),
    )
    .await;
    store(
        "productRetrieveForMedia",
        1,
        json!({ "data": { "productRetrieve": { "name": "Wanted", "media": [
            { "type": "VIDEO", "role": "PREVIEW", "url": "https://image.example/v.mp4" },
            { "type": "IMAGE", "role": "BACKGROUND", "url": "https://image.example/b.png" },
            { "type": "IMAGE", "role": "MASTER", "url": "https://image.example/m.png" }
        ]}}}),
    )
    .await;
    store(
        "conceptRetrieveForMedia",
        1,
        json!({ "data": { "conceptRetrieve": { "name": "Announced", "media": null } } }),
    )
    .await;
    let report: SyncReport = app.ok(Method::POST, sync, Value::Null).await;
    assert_eq!(report.wishlist_error, None);
    assert_eq!(report.total, played + 2);
    let games = app.library().await.platform_games;
    let wanted = games.iter().find(|g| g.name == "Wanted").unwrap();
    assert_eq!(wanted.list, AccountList::Wishlist);
    assert_eq!(
        wanted.image_url.as_deref(),
        Some("https://image.example/m.png")
    );
    assert!(games.iter().any(|g| g.name == "Announced"));

    store(
        "wcaRetrieveWishlist",
        1,
        json!({ "data": { "storeWishlist": null },
                "errors": [{ "message": "Insufficient scope" }] }),
    )
    .await;
    let report: SyncReport = app.ok(Method::POST, sync, Value::Null).await;
    assert!(
        report
            .wishlist_error
            .unwrap()
            .contains("Insufficient scope")
    );
    let games = app.library().await.platform_games;
    assert!(games.iter().any(|g| g.name == "Wanted"), "kept");
}

#[tokio::test]
async fn reads_what_playstation_games_cost_and_what_ps_plus_has() {
    let app = TestApp::new().await;
    app.mock_psn().await;
    let product = |id: &str, ctas: Value| {
        Mock::given(method("GET"))
            .and(path("/psn_store/op"))
            .and(query_param(
                "operationName",
                "productRetrieveForCtasWithPrice",
            ))
            .and(query_param_contains("variables", id.to_owned()))
            .and(query_param_contains(
                "extensions",
                "911a43f47dbbf7b2f3d513d6237dedfd679e57af3f34787667a22ecad6a249cd",
            ))
            .and(has_header("authorization", "Bearer jwt"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "data": { "productRetrieve": { "webctas": ctas } } })),
            )
            .mount(&app.providers)
    };
    product(
        "IN-CATALOG",
        json!([
            { "type": "UPSELL_PS_PLUS_GAME_CATALOG", "price": { "basePriceValue": 7150,
              "discountedValue": 0, "currencyCode": "BRL", "isTiedToSubscription": true,
              "serviceBranding": ["PS_PLUS"], "tierLabel": "TIER_20" } },
            { "type": "ADD_TO_CART", "price": { "basePrice": "R$71,50", "basePriceValue": 7150,
              "discountedPrice": "R$35,75", "discountedValue": 3575, "currencyCode": "BRL",
              "serviceBranding": ["NONE"] } }
        ]),
    )
    .await;
    product(
        "PLAIN",
        json!([{ "type": "ADD_TO_CART", "price": { "basePrice": "R$99,90",
            "basePriceValue": 9990, "currencyCode": "BRL", "serviceBranding": ["NONE"] } }]),
    )
    .await;

    // A concept, a game not for sale yet, is not asked about.
    let offers: Vec<PlayStationOffer> = app
        .ok(
            Method::POST,
            "/api/prices/playstation",
            json!(["UP1-IN-CATALOG", "UP1-PLAIN", "10001"]),
        )
        .await;
    assert_eq!(offers.len(), 2);
    let catalog = offers
        .iter()
        .find(|o| o.product_id == "UP1-IN-CATALOG")
        .unwrap();
    assert_eq!(catalog.catalog, Some(PlusTier::Extra));
    assert_eq!(catalog.price.as_ref().map(|p| p.discount_percent), Some(50));
    let plain = offers.iter().find(|o| o.product_id == "UP1-PLAIN").unwrap();
    assert_eq!(plain.catalog, None);
    assert_eq!(plain.price.as_ref().map(|p| p.current), Some(9990));

    // What they cost today is kept, as for Steam.
    let history: Vec<PricePoint> = app
        .ok(
            Method::GET,
            "/api/prices/playstation/UP1-IN-CATALOG/history",
            Value::Null,
        )
        .await;
    assert_eq!(history.len(), 1);
    assert_eq!(
        (history[0].current, history[0].discount_percent),
        (3575, 50)
    );
}

#[tokio::test]
async fn finds_the_playstation_offer_of_a_game_wished_elsewhere() {
    let app = TestApp::new().await;
    app.mock_psn().await;
    let store = |operation: &str, variable: &str, body: Value| {
        Mock::given(method("GET"))
            .and(path("/psn_store/op"))
            .and(query_param("operationName", operation))
            .and(query_param_contains("variables", variable.to_owned()))
            .and(has_header("authorization", "Bearer jwt"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&app.providers)
    };
    store(
        "getSearchResults",
        "Celeste",
        json!({ "data": { "universalSearch": { "results": [
            { "__typename": "Product", "id": "UP2120-CELESTE", "name": "Celeste",
              "storeDisplayClassification": "FULL_GAME" },
            { "__typename": "Product", "id": "UP1-DLC", "name": "Celeste Pack",
              "storeDisplayClassification": "LEVEL" }
        ]}}}),
    )
    .await;
    store(
        "getSearchResults",
        "Nowhere",
        json!({ "data": { "universalSearch": { "results": [] } } }),
    )
    .await;
    store(
        "productRetrieveForCtasWithPrice",
        "UP2120-CELESTE",
        json!({ "data": { "productRetrieve": { "webctas": [
            { "type": "UPSELL_PS_PLUS_GAME_CATALOG", "price": { "basePriceValue": 11490,
              "currencyCode": "BRL", "isTiedToSubscription": true,
              "serviceBranding": ["PS_PLUS"], "tierLabel": "TIER_20" } },
            { "type": "ADD_TO_CART", "price": { "basePrice": "R$114,90",
              "basePriceValue": 11490, "currencyCode": "BRL", "serviceBranding": ["NONE"] } }
        ]}}}),
    )
    .await;

    let found: Vec<FoundOffer> = app
        .ok(
            Method::POST,
            "/api/prices/playstation/search",
            json!(["Celeste", "Nowhere"]),
        )
        .await;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].title, "Celeste");
    assert_eq!(found[0].offer.product_id, "UP2120-CELESTE");
    assert_eq!(found[0].offer.catalog, Some(PlusTier::Extra));
}

/// The icon of a game comes from SteamGridDB, the first one not flagged, and is kept: asked again,
/// SteamGridDB is not asked twice.
#[tokio::test]
async fn finds_the_icon_of_a_game_and_keeps_it() {
    let app = TestApp::new().await;
    Mock::given(method("GET"))
        .and(path("/steamgriddb/icons/steam/367520"))
        .and(query_param("mimes", "image/png"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "success": true,
            "data": [
                { "url": "https://cdn/flagged.png", "thumb": "t", "nsfw": true },
                { "url": "https://cdn/knight.png", "thumb": "t", "nsfw": false }
            ] })),
        )
        .expect(1)
        .mount(&app.providers)
        .await;
    for _ in 0..2 {
        let icon: Option<String> = app
            .ok(
                Method::GET,
                "/api/icon?title=Hollow%20Knight&steam_app_id=367520",
                Value::Null,
            )
            .await;
        assert_eq!(icon.as_deref(), Some("https://cdn/knight.png"));
    }
}

#[tokio::test]
async fn searches_vndb_and_flags_explicit_covers() {
    let app = TestApp::new().await;
    app.mock(
        "POST",
        "/vndb/vn",
        json!({ "results": [{
            "id": "v97", "title": "Saya no Uta", "alttitle": "沙耶の唄", "released": "2003-12-26",
            "image": { "url": "https://t.vndb.org/cv/1.jpg", "sexual": 0.1, "violence": 1.9 },
            "description": "[b]Text[/b]", "developers": [{ "name": "Nitroplus" }]
        }]}),
    )
    .await;
    let results: Vec<SearchResult> = app
        .ok(Method::GET, "/api/search?provider=vndb&q=saya", Value::Null)
        .await;
    assert_eq!(results[0].external_id, "v97");
    assert_eq!(results[0].summary.as_deref(), Some("Text"));
    assert!(results[0].cover_explicit);
}

#[tokio::test]
async fn finds_artwork_by_title() {
    let app = TestApp::new().await;
    app.mock(
        "GET",
        "/steamgriddb/search/autocomplete/What%3F%20A%2FB",
        json!({ "success": true, "data": [{ "id": 5, "name": "x" }] }),
    )
    .await;
    Mock::given(method("GET"))
        .and(path("/steamgriddb/grids/game/5"))
        .and(query_param("types", "static"))
        .and(has_header("authorization", "Bearer sgdb-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "success": true, "data": [
            { "url": "https://cdn.example/a.png", "thumb": "https://cdn.example/a.jpg", "nsfw": false }
        ]})))
        .mount(&app.providers)
        .await;
    let images: Vec<Artwork> = app
        .ok(
            Method::GET,
            "/api/artwork?kind=cover&title=What%3F%20A%2FB",
            Value::Null,
        )
        .await;
    assert_eq!(images.len(), 1);
}

#[tokio::test]
async fn offers_the_games_of_steamgriddb_to_choose_from() {
    let app = TestApp::new().await;
    app.mock(
        "GET",
        "/steamgriddb/search/autocomplete/Ys",
        json!({ "success": true, "data": [
            { "id": 1, "name": "Ys Origin", "release_date": 1166745600 },
            { "id": 2, "name": "Ys I" },
        ]}),
    )
    .await;
    app.mock(
        "GET",
        "/steamgriddb/grids/game/2",
        json!({ "success": true, "data": [
            { "url": "https://cdn.example/a.png", "thumb": "https://cdn.example/a.jpg" }
        ]}),
    )
    .await;
    let games: Vec<ArtworkGame> = app
        .ok(Method::GET, "/api/artwork/games?title=Ys", Value::Null)
        .await;
    assert_eq!(games.len(), 2);
    assert_eq!(games[0].year, Some(2006));
    assert_eq!(games[1].year, None);

    // The game picked wins over the Steam app the catalogue knows.
    let images: Vec<Artwork> = app
        .ok(
            Method::GET,
            "/api/artwork?kind=cover&title=Ys&steam_app_id=9&game=2",
            Value::Null,
        )
        .await;
    assert_eq!(images.len(), 1);

    // A Steam app SteamGridDB does not know is looked up by title. The mock answers 404 to it.
    app.mock(
        "GET",
        "/steamgriddb/grids/game/1",
        json!({ "success": true, "data": [] }),
    )
    .await;
    let images: Vec<Artwork> = app
        .ok(
            Method::GET,
            "/api/artwork?kind=cover&title=Ys&steam_app_id=9",
            Value::Null,
        )
        .await;
    assert!(images.is_empty());
}

#[tokio::test]
async fn finds_banners_on_rawg() {
    let app = TestApp::new().await;
    Mock::given(method("GET"))
        .and(path("/rawg/games"))
        .and(query_param("search", "Hades"))
        .and(query_param("key", "rawg-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "count": 1,
            "results": [{ "id": 274755, "name": "Hades", "released": "2020-09-17",
                          "background_image": "https://media.rawg.io/media/games/1f4/bg.jpg" }]
        })))
        .mount(&app.providers)
        .await;
    Mock::given(method("GET"))
        .and(path("/rawg/games/274755"))
        .and(query_param("key", "rawg-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 274755,
            "background_image": "https://media.rawg.io/media/games/1f4/bg.jpg",
            "background_image_additional": "https://media.rawg.io/media/screenshots/a/more.jpg"
        })))
        .mount(&app.providers)
        .await;
    Mock::given(method("GET"))
        .and(path("/rawg/games/274755/screenshots"))
        .and(query_param("key", "rawg-key"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "results": [
            // The art of the page again, which is not offered twice.
            { "id": 1, "image": "https://media.rawg.io/media/games/1f4/bg.jpg" },
            { "id": 2, "image": "https://media.rawg.io/media/screenshots/b/shot.jpg" },
            { "id": 3, "image": "https://media.rawg.io/media/screenshots/c/gone.jpg",
              "is_deleted": true }
        ] })),
        )
        .mount(&app.providers)
        .await;

    let games: Vec<ArtworkGame> = app
        .ok(
            Method::GET,
            "/api/artwork/games?source=rawg&title=Hades",
            Value::Null,
        )
        .await;
    assert_eq!((games[0].id, games[0].year), (274755, Some(2020)));
    let images: Vec<Artwork> = app
        .ok(
            Method::GET,
            "/api/artwork?source=rawg&kind=hero&title=x&game=274755",
            Value::Null,
        )
        .await;
    let urls: Vec<&str> = images.iter().map(|image| image.url.as_str()).collect();
    assert_eq!(
        urls,
        [
            "https://media.rawg.io/media/games/1f4/bg.jpg",
            "https://media.rawg.io/media/screenshots/a/more.jpg",
            "https://media.rawg.io/media/screenshots/b/shot.jpg",
        ]
    );
    assert_eq!(
        images[0].thumb_url,
        "https://media.rawg.io/media/resize/640/-/games/1f4/bg.jpg"
    );
    // No box art on RAWG: a cover is asked of SteamGridDB.
    let covers: Vec<Artwork> = app
        .ok(
            Method::GET,
            "/api/artwork?source=rawg&kind=cover&title=x&game=274755",
            Value::Null,
        )
        .await;
    assert!(covers.is_empty());
}

#[tokio::test]
async fn provider_problems_are_reported_without_leaking_credentials() {
    let app = TestApp::with_credentials(Credentials::default()).await;
    let (status, body) = app
        .send(Method::GET, "/api/search?provider=igdb&q=x", Body::empty())
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(String::from_utf8_lossy(&body).contains("IGDB is not configured"));

    let app = TestApp::new().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
        .mount(&app.providers)
        .await;
    let (status, body) = app
        .send(
            Method::POST,
            "/api/platform-games/sync/steam",
            Body::empty(),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(!String::from_utf8_lossy(&body).contains("steam-key"));
}

impl TestApp {
    async fn create_game(&self, input: Value) -> Game {
        self.ok(Method::POST, "/api/games", input).await
    }

    async fn find_time_to_beat(&self, id: i64) -> Game {
        let uri = format!("/api/games/{id}/time-to-beat");
        self.ok(Method::POST, &uri, Value::Null).await
    }

    async fn mock_igdb_times(&self, game_id: i64, reply: Value) {
        self.mock(
            "POST",
            "/twitch/token",
            json!({ "access_token": "t", "expires_in": 3600 }),
        )
        .await;
        Mock::given(method("POST"))
            .and(path("/igdb/game_time_to_beats"))
            .and(body_string_contains(format!("where game_id = {game_id};")))
            .respond_with(ResponseTemplate::new(200).set_body_json(reply))
            .mount(&self.providers)
            .await;
    }

    /// The search of HowLongToBeat under `api`, such as `/api/search/site`.
    async fn mock_hltb(&self, api: &str, results: Value) {
        self.mock(
            "GET",
            &format!("/hltb{api}/init"),
            json!({ "token": "hltb-token", "hpKey": "hp-k", "hpVal": "hp-v" }),
        )
        .await;
        Mock::given(method("POST"))
            .and(path(format!("/hltb{api}")))
            .and(has_header("x-auth-token", "hltb-token"))
            .and(has_header("x-hp-key", "hp-k"))
            .and(body_partial_json(
                json!({ "searchTerms": ["Echoes", "of", "Dust"], "hp-k": "hp-v" }),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": results })))
            .mount(&self.providers)
            .await;
    }
}

fn hltb_game(id: i64, name: &str, year: i64) -> Value {
    json!({ "game_id": id, "game_name": name, "game_alias": "", "release_world": year,
            "comp_main": 36000, "comp_plus": 54000, "comp_100": 0, "comp_all_count": 120 })
}

#[tokio::test]
async fn time_to_beat_comes_from_igdb_and_is_forgotten_with_another_game() {
    let app = TestApp::new().await;
    let game = app
        .create_game(json!({ "title": "Echoes of Dust", "igdb_id": 7 }))
        .await;
    app.mock_igdb_times(
        7,
        json!([{ "hastily": 30000, "normally": 45000, "completely": 0, "count": 12 }]),
    )
    .await;

    let found = app.find_time_to_beat(game.id).await;
    let times = found.time_to_beat.unwrap();
    assert_eq!(times.source, TimeSource::Igdb);
    assert_eq!(
        (times.main, times.extra, times.complete, times.submissions),
        (Some(30000), Some(45000), None, Some(12))
    );
    assert_eq!(found.updated_at, game.updated_at);

    let mut input = serde_json::to_value(&found.data).unwrap();
    input["notes"] = json!("still the same game");
    let uri = format!("/api/games/{}", game.id);
    let kept: Game = app.ok(Method::PUT, &uri, input.clone()).await;
    assert!(kept.time_to_beat.is_some());
    input["igdb_id"] = json!(8);
    let changed: Game = app.ok(Method::PUT, &uri, input).await;
    assert_eq!(changed.time_to_beat, None);
}

#[tokio::test]
async fn time_to_beat_falls_back_to_howlongtobeat() {
    let app = TestApp::new().await;
    let game = app
        .create_game(json!({ "title": "Echoes of Dust", "igdb_id": 7 }))
        .await;
    app.mock_igdb_times(7, json!([])).await;
    app.mock_hltb(
        "/api/search/site",
        json!([
            hltb_game(1, "Echoes of Dust", 2020),
            hltb_game(2, "Echoes of Dust: Prologue", 2019)
        ]),
    )
    .await;

    let times = app.find_time_to_beat(game.id).await.time_to_beat.unwrap();
    assert_eq!(times.source, TimeSource::Howlongtobeat);
    assert_eq!(times.external_id, "1");
    assert_eq!((times.main, times.complete), (Some(36000), None));
}

#[tokio::test]
async fn howlongtobeat_is_followed_when_it_moves_its_api() {
    let app = TestApp::with_credentials(Credentials::default()).await;
    let game = app.create_game(json!({ "title": "Echoes of Dust" })).await;
    Mock::given(method("GET"))
        .and(path("/hltb/"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"<script src="/_next/static/chunks/main.js"></script>
               <script src="/_next/static/chunks/search.js"></script>"#,
        ))
        .mount(&app.providers)
        .await;
    app.mock_hltb(
        "/api/finder/v2",
        json!([hltb_game(1, "Echoes of Dust", 2020)]),
    )
    .await;
    Mock::given(method("GET"))
        .and(path("/hltb/_next/static/chunks/search.js"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string("fetch(`/api/finder/v2/init?t=${Date.now()}`)"),
        )
        .mount(&app.providers)
        .await;

    let times = app.find_time_to_beat(game.id).await.time_to_beat.unwrap();
    assert_eq!(times.source, TimeSource::Howlongtobeat);
}

#[tokio::test]
async fn time_to_beat_stays_empty_when_in_doubt() {
    let app = TestApp::with_credentials(Credentials::default()).await;
    let game = app.create_game(json!({ "title": "Echoes of Dust" })).await;
    app.mock_hltb(
        "/api/search/site",
        json!([
            hltb_game(1, "Echoes of Dust", 2020),
            hltb_game(2, "Echoes of Dust", 2024)
        ]),
    )
    .await;
    assert_eq!(app.find_time_to_beat(game.id).await.time_to_beat, None);
}

#[tokio::test]
async fn hidden_account_games_stay_hidden_across_syncs() {
    let app = TestApp::new().await;
    app.mock_steam(
        json!([{ "appid": 10, "name": "Control" }, { "appid": 20, "name": "Demo" }]),
        json!({}),
    )
    .await;
    let sync = "/api/platform-games/sync/steam";
    let _: Value = app.ok(Method::POST, sync, Value::Null).await;

    let hide = |external_id: &str, hidden: bool| json!({ "platform": "steam", "external_id": external_id, "hidden": hidden });
    let hidden: PlatformGame = app
        .ok(Method::PUT, "/api/platform-games/hidden", hide("20", true))
        .await;
    assert!(hidden.hidden);

    let _: Value = app.ok(Method::POST, sync, Value::Null).await;
    let hidden_now = |library: Library| -> Vec<String> {
        library
            .platform_games
            .into_iter()
            .filter(|game| game.hidden)
            .map(|game| game.external_id)
            .collect()
    };
    assert_eq!(hidden_now(app.library().await), ["20"]);

    let shown: PlatformGame = app
        .ok(Method::PUT, "/api/platform-games/hidden", hide("20", false))
        .await;
    assert!(!shown.hidden);
    assert!(hidden_now(app.library().await).is_empty());

    let (status, _) = app
        .send(
            Method::PUT,
            "/api/platform-games/hidden",
            Body::from(hide("99", true).to_string()),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Chosen in the library, the images outlive the syncs and go with the game into the catalogue.
#[tokio::test]
async fn images_of_an_account_game_survive_syncs_and_enter_the_catalogue() {
    let app = TestApp::new().await;
    app.mock_steam(json!([{ "appid": 10, "name": "Control" }]), json!({}))
        .await;
    let sync = "/api/platform-games/sync/steam";
    let _: Value = app.ok(Method::POST, sync, Value::Null).await;
    let artwork = "/api/platform-games/artwork";
    let give = |id: &str, cover: Option<&str>, hero: Option<&str>| {
        json!({ "platform": "steam", "external_id": id, "cover_url": cover,
                "cover_explicit": cover.is_some(), "hero_url": hero })
    };
    let (cover, hero) = (Some("https://cdn/cover.png"), Some("https://cdn/hero.png"));

    let game: PlatformGame = app.ok(Method::PUT, artwork, give("10", cover, hero)).await;
    assert_eq!((game.cover(), game.cover_explicit()), (cover, true));
    assert!(!game.image_explicit, "what the store says stays");

    let reset: PlatformGame = app.ok(Method::PUT, artwork, give("10", None, None)).await;
    assert!(reset.artwork.is_empty());
    assert_ne!(reset.cover(), cover);

    let _: PlatformGame = app.ok(Method::PUT, artwork, give("10", cover, hero)).await;
    let _: Value = app.ok(Method::POST, sync, Value::Null).await;
    assert_eq!(app.library().await.platform_games[0].cover(), cover);

    let added: Game = app
        .ok(
            Method::POST,
            "/api/platform-games/add",
            json!({ "platform": "steam", "external_id": "10" }),
        )
        .await;
    assert_eq!(added.data.cover_url.as_deref(), cover);
    assert!(added.data.cover_explicit);
    assert_eq!(added.data.hero_url.as_deref(), hero);

    // Changed in the catalogue, they change in the account, which keeps them once the game leaves.
    let uri = format!("/api/games/{}", added.id);
    let other = Some("https://cdn/other.png");
    let mut edited = added.data;
    edited.cover_url = other.map(str::to_owned);
    let _: Game = app.ok(Method::PUT, &uri, json!(edited)).await;
    let (status, _) = app.send(Method::DELETE, &uri, Body::empty()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let left = app.library().await.platform_games.remove(0);
    assert_eq!((left.game_id, left.cover()), (None, other));

    for (body, expected) in [
        (give("99", cover, None), StatusCode::NOT_FOUND),
        (
            give("10", Some("file:///c:/x"), None),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let (status, _) = app
            .send(Method::PUT, artwork, Body::from(body.to_string()))
            .await;
        assert_eq!(status, expected);
    }
}

#[tokio::test]
async fn steam_prices_come_in_reais_and_are_kept_for_a_while() {
    let app = TestApp::new().await;
    Mock::given(method("GET"))
        .and(path("/steam_store/appdetails"))
        .and(query_param("cc", "br"))
        .and(query_param("filters", "price_overview"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "10": { "success": true, "data": { "price_overview": {
                "currency": "BRL", "initial": 19990, "final": 9995, "discount_percent": 50,
                "initial_formatted": "R$ 199,90", "final_formatted": "R$ 99,95" } } },
            "20": { "success": true, "data": [] },
            "30": { "success": false }
        })))
        // A second request would mean the cache did not work.
        .expect(1)
        .mount(&app.providers)
        .await;

    for _ in 0..2 {
        let prices: Vec<StorePrice> = app
            .ok(Method::POST, "/api/prices/steam", json!([10, 20, 30]))
            .await;
        assert_eq!(prices.len(), 1);
        assert_eq!(prices[0].steam_app_id, 10);
        assert_eq!(prices[0].current_formatted, "R$ 99,95");
        assert_eq!(prices[0].discount_percent, 50);
    }
    // Asked twice the same day, the history keeps one line for it, and none for what has no price.
    let history: Vec<PricePoint> = app
        .ok(Method::GET, "/api/prices/steam/10/history", Value::Null)
        .await;
    assert_eq!(history.len(), 1);
    let seen = &history[0];
    assert_eq!(seen.seen_on, chrono::Utc::now().date_naive());
    assert_eq!(
        (seen.current, seen.initial, seen.discount_percent),
        (9995, 19990, 50)
    );
    assert_eq!(seen.currency, "BRL");
    let nothing: Vec<PricePoint> = app
        .ok(Method::GET, "/api/prices/steam/20/history", Value::Null)
        .await;
    assert!(nothing.is_empty());
}

#[tokio::test]
async fn steam_prices_survive_a_part_the_store_refuses() {
    let app = TestApp::new().await;
    // The first 100 ids go together, the 101st alone.
    Mock::given(method("GET"))
        .and(path("/steam_store/appdetails"))
        .and(query_param("appids", "101"))
        .respond_with(ResponseTemplate::new(500))
        .with_priority(1)
        .mount(&app.providers)
        .await;
    Mock::given(method("GET"))
        .and(path("/steam_store/appdetails"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "10": { "success": true, "data": { "price_overview": {
                "currency": "BRL", "initial": 19990, "final": 19990, "discount_percent": 0,
                "initial_formatted": "R$ 199,90", "final_formatted": "R$ 199,90" } } }
        })))
        .mount(&app.providers)
        .await;

    let ids: Vec<i64> = (1..=101).collect();
    let prices: Vec<StorePrice> = app.ok(Method::POST, "/api/prices/steam", json!(ids)).await;
    assert_eq!(prices.len(), 1);
    assert_eq!(prices[0].steam_app_id, 10);

    // With every part refused, the failure is the answer.
    let (status, _) = app
        .send(
            Method::POST,
            "/api/prices/steam",
            Body::from(json!([101]).to_string()),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
}

impl TestApp {
    /// What Steam answers when asked with the family licences.
    async fn mock_family(&self, games: Value) {
        Mock::given(method("GET"))
            .and(path("/steam_api/IPlayerService/GetOwnedGames/v1/"))
            .and(query_param("include_family_licenses", "1"))
            .and(query_param("key", "steam-key"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(json!({ "response": { "games": games } })),
            )
            .with_priority(1)
            .mount(&self.providers)
            .await;
    }
}

#[tokio::test]
async fn steam_family_games_are_synced_and_kept_when_the_family_fails() {
    let app = TestApp::new().await;
    app.mock_steam(json!([{ "appid": 10, "name": "Control" }]), json!({}))
        .await;
    app.mock_family(json!([
        { "appid": 10, "name": "Control" },
        { "appid": 20, "name": "Resident Evil Requiem", "playtime_forever": 95 }
    ]))
    .await;
    let sync = "/api/platform-games/sync/steam";
    let report: SyncReport = app.ok(Method::POST, sync, Value::Null).await;
    assert_eq!(report.family_error, None);
    let steam = |library: Library| -> Vec<(String, bool, i64)> {
        let mut games: Vec<_> = library
            .platform_games
            .into_iter()
            .map(|game| (game.external_id, game.shared, game.playtime_minutes))
            .collect();
        games.sort();
        games
    };
    let expected = [("10".to_owned(), false, 0), ("20".to_owned(), true, 95)];
    assert_eq!(steam(app.library().await), expected);

    app.providers.reset().await;
    app.mock_steam(json!([{ "appid": 10, "name": "Control" }]), json!({}))
        .await;
    Mock::given(method("GET"))
        .and(path("/steam_api/IPlayerService/GetOwnedGames/v1/"))
        .and(query_param("include_family_licenses", "1"))
        .respond_with(ResponseTemplate::new(500))
        .with_priority(1)
        .mount(&app.providers)
        .await;
    let report: SyncReport = app.ok(Method::POST, sync, Value::Null).await;
    assert!(report.family_error.unwrap().contains("Steam family"));
    assert_eq!(steam(app.library().await), expected);
}

#[tokio::test]
async fn achievements_come_from_steam_and_playstation() {
    let app = TestApp::new().await;
    app.mock_steam(json!([{ "appid": 10, "name": "Astro Bot" }]), json!({}))
        .await;
    app.mock_psn().await;
    for platform in ["steam", "playstation"] {
        let uri = format!("/api/platform-games/sync/{platform}");
        let _: Value = app.ok(Method::POST, &uri, Value::Null).await;
    }
    let game = app.create_game(json!({ "title": "Astro Bot" })).await;
    for (platform, external_id) in [("steam", "10"), ("playstation", "PPSA1")] {
        let link = json!({ "platform": platform, "external_id": external_id,
                           "game_id": game.id, "finished_id": null });
        let _: PlatformGame = app.ok(Method::PUT, "/api/platform-games/link", link).await;
    }

    app.mock(
        "GET",
        "/steam_api/ISteamUserStats/GetSchemaForGame/v2/",
        json!({ "game": { "availableGameStats": { "achievements": [
            { "name": "A1", "displayName": "Primeiro passo", "description": "Comece",
              "icon": "https://cdn/a1.jpg", "icongray": "https://cdn/a1g.jpg", "hidden": 0 },
            { "name": "A2", "displayName": "Segredo", "icon": "https://cdn/a2.jpg",
              "icongray": "https://cdn/a2g.jpg", "hidden": 1 }
        ] } } }),
    )
    .await;
    app.mock(
        "GET",
        "/steam_api/ISteamUserStats/GetPlayerAchievements/v1/",
        json!({ "playerstats": { "success": true, "achievements": [
            { "apiname": "A1", "achieved": 1, "unlocktime": 1700000000 },
            { "apiname": "A2", "achieved": 0, "unlocktime": 0 }
        ] } }),
    )
    .await;
    app.mock(
        "GET",
        "/steam_api/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v2/",
        json!({ "achievementpercentages": { "achievements": [
            { "name": "A1", "percent": "81.5" }, { "name": "A2", "percent": 3.25 }
        ] } }),
    )
    .await;
    Mock::given(method("GET"))
        .and(path(
            "/psn_api/trophy/v1/npCommunicationIds/N1/trophyGroups/all/trophies",
        ))
        .and(query_param("npServiceName", "trophy2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "trophies": [
            { "trophyId": 0, "trophyHidden": false, "trophyType": "platinum",
              "trophyName": "Platina", "trophyDetail": "Tudo", "trophyIconUrl": "https://psn/0.png" }
        ] })))
        .mount(&app.providers)
        .await;
    Mock::given(method("GET"))
        .and(path(
            "/psn_api/trophy/v1/users/me/npCommunicationIds/N1/trophyGroups/all/trophies",
        ))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "trophies": [
            { "trophyId": 0, "earned": true, "earnedDateTime": "2026-06-20T10:00:00Z",
              "trophyEarnedRate": "12.5" }
        ] })),
        )
        .mount(&app.providers)
        .await;

    let uri = format!("/api/games/{}/achievements", game.id);
    let report: AchievementReport = app.ok(Method::GET, &uri, Value::Null).await;
    assert_eq!(report.errors, Vec::<String>::new());
    let steam = report
        .sets
        .iter()
        .find(|set| set.platform == Platform::Steam)
        .unwrap();
    let first = &steam.achievements[0];
    assert!(first.unlocked && first.unlocked_at.is_some());
    assert_eq!(first.rarity, Some(81.5));
    let secret = &steam.achievements[1];
    assert!(secret.hidden && !secret.unlocked);
    assert_eq!(secret.icon_url.as_deref(), Some("https://cdn/a2g.jpg"));
    let psn = report
        .sets
        .iter()
        .find(|set| set.platform == Platform::Playstation)
        .unwrap();
    assert_eq!(psn.achievements[0].grade, Some(TrophyGrade::Platinum));
    assert!(psn.achievements[0].unlocked);

    // Of one account alone, for a game that is not in the catalogue.
    let uri = "/api/platform-games/achievements?platform=steam&external_id=10";
    let alone: AchievementReport = app.ok(Method::GET, uri, Value::Null).await;
    assert_eq!(alone.sets, vec![steam.clone()]);
}

#[tokio::test]
async fn trophies_are_found_by_title_id_when_the_names_differ() {
    let app = TestApp::new().await;
    app.mock_psn().await;
    // The trophy list carries another name, so the sync cannot pair them.
    Mock::given(method("GET"))
        .and(path("/psn_api/trophy/v1/users/me/trophyTitles"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "trophyTitles": [] })))
        .with_priority(1)
        .mount(&app.providers)
        .await;
    let sync = "/api/platform-games/sync/playstation";
    let _: Value = app.ok(Method::POST, sync, Value::Null).await;
    let game = app.create_game(json!({ "title": "Astro Bot" })).await;
    let link = json!({ "platform": "playstation", "external_id": "PPSA1",
                       "game_id": game.id, "finished_id": null });
    let _: PlatformGame = app.ok(Method::PUT, "/api/platform-games/link", link).await;

    Mock::given(method("GET"))
        .and(path("/psn_api/trophy/v1/users/me/titles/trophyTitles"))
        .and(query_param("npTitleIds", "PPSA1"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "titles": [{
            "npTitleId": "PPSA1",
            "trophyTitles": [{ "npCommunicationId": "N7", "npServiceName": "trophy2" }]
        }] })),
        )
        .mount(&app.providers)
        .await;
    for (prefix, body) in [
        (
            "",
            json!({ "trophies": [{ "trophyId": 3, "trophyType": "gold",
                                     "trophyName": "Ouro", "trophyHidden": false }] }),
        ),
        (
            "users/me/",
            json!({ "trophies": [{ "trophyId": 3, "earned": false }] }),
        ),
    ] {
        Mock::given(method("GET"))
            .and(path(format!(
                "/psn_api/trophy/v1/{prefix}npCommunicationIds/N7/trophyGroups/all/trophies"
            )))
            .and(query_param("npServiceName", "trophy2"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&app.providers)
            .await;
    }

    let uri = format!("/api/games/{}/achievements", game.id);
    let report: AchievementReport = app.ok(Method::GET, &uri, Value::Null).await;
    assert_eq!(report.errors, Vec::<String>::new());
    let trophy = &report.sets[0].achievements[0];
    assert_eq!(trophy.grade, Some(TrophyGrade::Gold));
    assert!(!trophy.unlocked);
}

#[tokio::test]
async fn steam_images_follow_the_store_paths() {
    let app = TestApp::new().await;
    app.mock_steam(
        json!([
            { "appid": 10, "name": "PEAK" },
            { "appid": 20, "name": "Old" },
            { "appid": 30, "name": "No Box" },
        ]),
        json!({}),
    )
    .await;
    app.mock(
        "GET",
        "/steam_api/IStoreBrowseService/GetItems/v1",
        json!({ "response": { "store_items": [{ "appid": 10, "assets": {
            "asset_url_format": "steam/apps/10/abc123/${FILENAME}?t=7",
            "header": "header.jpg",
            "library_capsule": "box.jpg",
            "library_capsule_2x": "box_2x.jpg"
        } }, { "appid": 30, "assets": {
            "asset_url_format": "steam/apps/30/${FILENAME}",
            "header": "header.jpg"
        } }] } }),
    )
    .await;
    let _: Value = app
        .ok(Method::POST, "/api/platform-games/sync/steam", Value::Null)
        .await;
    let games: HashMap<String, PlatformGame> = app
        .library()
        .await
        .platform_games
        .into_iter()
        .map(|game| (game.external_id.clone(), game))
        .collect();
    let art = |id: &str| {
        let game = &games[id];
        let file = |url: &str| url.rsplit_once("/steam/apps/").unwrap().1.to_owned();
        (
            file(game.image_url.as_deref().unwrap()),
            file(game.cover().unwrap()),
        )
    };
    let pair = |banner: &str, cover: &str| (banner.to_owned(), cover.to_owned());
    assert_eq!(
        art("10"),
        pair("10/abc123/header.jpg?t=7", "10/abc123/box_2x.jpg?t=7")
    );
    assert_eq!(
        art("20"),
        pair("20/header.jpg", "20/library_600x900_2x.jpg"),
        "the plain addresses, when the store says nothing"
    );
    assert_eq!(
        art("30"),
        pair("30/header.jpg", "30/header.jpg"),
        "the banner, when there is no box art"
    );
}

/// Steam lists the software the user owns among the games. What the store sells as something
/// else is left out; what it no longer lists is kept, as most of it is old games.
#[tokio::test]
async fn steam_sync_leaves_software_out() {
    let app = TestApp::new().await;
    app.mock_steam(
        json!([
            { "appid": 10, "name": "PEAK" },
            { "appid": 431960, "name": "Wallpaper Engine" },
            { "appid": 20, "name": "Delisted" }
        ]),
        json!({}),
    )
    .await;
    app.mock(
        "GET",
        "/steam_api/IStoreBrowseService/GetItems/v1",
        json!({ "response": { "store_items": [
            { "appid": 10, "type": 0 },
            { "appid": 431960, "type": 6 }
        ] } }),
    )
    .await;
    let _: Value = app
        .ok(Method::POST, "/api/platform-games/sync/steam", Value::Null)
        .await;
    let mut names: Vec<String> = app
        .library()
        .await
        .platform_games
        .into_iter()
        .map(|game| game.name)
        .collect();
    names.sort();
    assert_eq!(names, ["Delisted", "PEAK"]);
}

#[tokio::test]
async fn steam_sync_asks_for_free_licences_and_unvetted_apps() {
    let app = TestApp::new().await;
    app.mock_steam(json!([{ "appid": 10, "name": "Control" }]), json!({}))
        .await;
    Mock::given(method("GET"))
        .and(path("/steam_api/IPlayerService/GetOwnedGames/v1/"))
        .and(query_param("include_free_sub", "1"))
        .and(query_param("skip_unvetted_apps", "0"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "response": {
            "games": [{ "appid": 10, "name": "Control" }, { "appid": 30, "name": "Katawa Shoujo" }]
        } })),
        )
        .with_priority(1)
        .mount(&app.providers)
        .await;
    let _: Value = app
        .ok(Method::POST, "/api/platform-games/sync/steam", Value::Null)
        .await;
    let names: Vec<String> = app
        .library()
        .await
        .platform_games
        .into_iter()
        .map(|game| game.name)
        .collect();
    assert!(names.contains(&"Katawa Shoujo".to_owned()));
}

/// Two copies of a game become one: the playthroughs, the account game, the collection, the queue
/// and the images of the other go to the one kept, which takes what it lacked.
#[tokio::test]
async fn merging_folds_a_duplicate_into_the_game_kept() {
    let app = TestApp::new().await;
    app.mock_psn().await;
    let sync = "/api/platform-games/sync/playstation";
    let _: SyncReport = app.ok(Method::POST, sync, Value::Null).await;
    let keep: Game = app
        .ok(
            Method::POST,
            "/api/games",
            json!({ "title": "Hollow Knight", "platform": "PC" }),
        )
        .await;
    let copy: Game = app
        .ok(
            Method::POST,
            "/api/games",
            json!({ "title": "Hollow Knight", "platform": "NS", "developer": "Team Cherry",
                    "cover_url": "https://cdn/hk.png", "genres": ["Metroidvania"],
                    "notes": "Na viagem" }),
        )
        .await;
    let finished: FinishedEntry = app
        .ok(
            Method::POST,
            "/api/finished",
            json!({ "game_id": copy.id, "finished_on": "2026-05-01", "rating": 9 }),
        )
        .await;
    let astro = app.library().await.platform_games[0].external_id.clone();
    let _: PlatformGame = app
        .ok(
            Method::PUT,
            "/api/platform-games/link",
            json!({ "platform": "playstation", "external_id": astro, "game_id": copy.id }),
        )
        .await;
    let shelf: Collection = app
        .ok(Method::POST, "/api/collections", json!({ "name": "Shelf" }))
        .await;
    let uri = format!("/api/collections/{}/games/{}", shelf.id, copy.id);
    let _: Collection = app.ok(Method::PUT, &uri, Value::Null).await;
    let _: Vec<i64> = app.ok(Method::PUT, "/api/up-next", json!([copy.id])).await;
    let uri = format!("/api/games/{}/gallery", copy.id);
    let _: GalleryImage = app
        .ok(
            Method::POST,
            &uri,
            json!({ "hash": "b".repeat(64), "format": "png" }),
        )
        .await;

    let uri = format!("/api/games/{}/merge", keep.id);
    let kept: Game = app
        .ok(Method::POST, &uri, json!({ "from": [copy.id] }))
        .await;
    // Its own platform stays; what it lacked comes from the copy.
    assert_eq!(kept.data.platform.as_deref(), Some("PC"));
    assert_eq!(kept.data.developer.as_deref(), Some("Team Cherry"));
    assert_eq!(kept.data.cover_url.as_deref(), Some("https://cdn/hk.png"));
    assert_eq!(kept.data.genres, ["Metroidvania"]);
    assert_eq!(kept.data.notes, "Na viagem");

    let library = app.library().await;
    assert!(library.games.iter().all(|game| game.id != copy.id));
    let moved = library
        .finished
        .iter()
        .find(|e| e.id == finished.id)
        .unwrap();
    assert_eq!(moved.data.game_id, keep.id);
    let linked = library
        .platform_games
        .iter()
        .find(|g| g.external_id == astro)
        .unwrap();
    assert_eq!(linked.game_id, Some(keep.id));
    assert_eq!(library.collections[0].game_ids, [keep.id]);
    assert_eq!(library.up_next, [keep.id]);
    assert_eq!(library.gallery.len(), 1);
    assert_eq!(library.gallery[0].game_id, keep.id);

    let (status, _) = app
        .send(Method::POST, &uri, json!({ "from": [] }).to_string().into())
        .await;
    assert!(status.is_client_error());
}

/// A game removed and put back is as it was: its playthroughs, the account game that stood for it,
/// its place in a collection and in the queue, and its images, all with their ids.
#[tokio::test]
async fn a_removed_game_comes_back_whole() {
    let app = TestApp::new().await;
    app.seed().await;
    app.mock_psn().await;
    let sync = "/api/platform-games/sync/playstation";
    let _: SyncReport = app.ok(Method::POST, sync, Value::Null).await;
    let library = app.library().await;
    let echoes = (library.games.iter())
        .find(|game| game.data.title == "Echoes of Dust")
        .unwrap()
        .id;
    let playthrough = (library.finished.iter())
        .find(|entry| entry.data.game_id == echoes)
        .unwrap()
        .id;
    let astro = (library.platform_games.iter())
        .find(|game| game.name == "ASTRO BOT")
        .unwrap()
        .external_id
        .clone();
    let _: PlatformGame = app
        .ok(
            Method::PUT,
            "/api/platform-games/link",
            json!({ "platform": "playstation", "external_id": astro, "game_id": echoes,
                    "finished_id": playthrough }),
        )
        .await;
    let other = library
        .games
        .iter()
        .find(|game| game.id != echoes)
        .unwrap()
        .id;
    let shelf: Collection = app
        .ok(Method::POST, "/api/collections", json!({ "name": "Shelf" }))
        .await;
    for game in [other, echoes] {
        let uri = format!("/api/collections/{}/games/{game}", shelf.id);
        let _: Collection = app.ok(Method::PUT, &uri, Value::Null).await;
    }
    let _: Vec<i64> = app
        .ok(Method::PUT, "/api/up-next", json!([echoes, other]))
        .await;
    let uri = format!("/api/games/{echoes}/gallery");
    let _: GalleryImage = app
        .ok(
            Method::POST,
            &uri,
            json!({ "hash": "a".repeat(64), "format": "png" }),
        )
        .await;

    let before: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    let removed = RemovedGame {
        game: before
            .games
            .iter()
            .find(|g| g.id == echoes)
            .unwrap()
            .clone(),
        finished: (before.finished.iter())
            .filter(|entry| entry.data.game_id == echoes)
            .cloned()
            .collect(),
        accounts: (before.platform_games.iter())
            .filter(|game| game.game_id == Some(echoes))
            .map(|game| GameLink {
                platform: game.platform,
                external_id: game.external_id.clone(),
                finished_id: game.finished_id,
            })
            .collect(),
        collections: before.collections.clone(),
        up_next: before.up_next.clone(),
        gallery: (before.gallery.iter())
            .filter(|image| image.game_id == echoes)
            .cloned()
            .collect(),
    };
    assert_eq!(removed.finished.len(), 2);
    assert_eq!(removed.accounts.len(), 1);

    let (status, _) = app
        .send(
            Method::DELETE,
            &format!("/api/games/{echoes}"),
            Body::empty(),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let gone: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    assert!(gone.games.iter().all(|game| game.id != echoes));
    assert_eq!(gone.up_next, [other]);

    let (status, _) = app
        .send(
            Method::POST,
            "/api/games/restore",
            serde_json::to_string(&removed).unwrap().into(),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let mut after: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    after.created_at = before.created_at;
    assert_eq!(after, before);

    // Put back twice, it is refused: the game is there already.
    let (status, _) = app
        .send(
            Method::POST,
            "/api/games/restore",
            serde_json::to_string(&removed).unwrap().into(),
        )
        .await;
    assert!(!status.is_success());
}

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

    let mut backup: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    assert_eq!((backup.games.len(), backup.finished.len()), (5, 5));
    assert_eq!(backup.up_next, queue);
    assert_eq!(backup.gallery.len(), 3);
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

#[tokio::test]
async fn a_collection_takes_the_order_and_the_tiers_the_user_gives() {
    let app = TestApp::new().await;
    app.seed().await;
    let games = app.library().await.games;
    let (first, second) = (games[0].id, games[1].id);
    let made: Collection = app
        .ok(Method::POST, "/api/collections", json!({ "name": "Tier" }))
        .await;
    for game in [first, second] {
        let uri = format!("/api/collections/{}/games/{game}", made.id);
        let _: Collection = app.ok(Method::PUT, &uri, Value::Null).await;
    }
    let order = format!("/api/collections/{}/order", made.id);
    let ordered: Collection = app.ok(Method::PUT, &order, json!([second, first])).await;
    assert_eq!(ordered.game_ids, [second, first]);
    // An order that leaves a game out, or names another, is refused.
    for wrong in [json!([second]), json!([second, first, 999_999])] {
        let (status, _) = app
            .send(Method::PUT, &order, wrong.to_string().into())
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    let tier_of = |game: i64| format!("/api/collections/{}/games/{game}/tier", made.id);
    let ranked: Collection = app
        .ok(Method::PUT, &tier_of(first), json!({ "tier": "s" }))
        .await;
    assert_eq!(ranked.tiers.get(&first), Some(&uroboros_shared::Tier::S));
    assert_eq!(ranked.tiers.get(&second), None);
    let (status, _) = app
        .send(
            Method::PUT,
            &tier_of(999_999),
            json!({ "tier": "a" }).to_string().into(),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Both go through a backup.
    let backup: Value = app.ok(Method::GET, "/api/backup", Value::Null).await;
    let (status, _) = app
        .send(Method::POST, "/api/restore", Body::from(backup.to_string()))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let collection = app.library().await.collections.remove(0);
    assert_eq!(collection.game_ids, [second, first]);
    assert_eq!(
        collection.tiers.get(&first),
        Some(&uroboros_shared::Tier::S)
    );

    let unranked: Collection = app
        .ok(Method::PUT, &tier_of(first), json!({ "tier": null }))
        .await;
    assert!(unranked.tiers.is_empty());
}

#[tokio::test]
async fn collections_are_named_filled_and_emptied_by_hand() {
    let app = TestApp::new().await;
    app.seed().await;
    let games = app.library().await.games;
    let (first, second) = (games[0].id, games[1].id);

    let made: Collection = app
        .ok(
            Method::POST,
            "/api/collections",
            json!({ "name": "  Resident Evil " }),
        )
        .await;
    assert_eq!(made.name, "Resident Evil");
    assert!(made.game_ids.is_empty());
    // One name, one collection, whatever the case.
    let (status, _) = app
        .send(
            Method::POST,
            "/api/collections",
            json!({ "name": "resident evil" }).to_string().into(),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = app
        .send(
            Method::POST,
            "/api/collections",
            json!({ "name": " " }).to_string().into(),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Games keep the order they came in, and come in once.
    let games_of = |id: i64| format!("/api/collections/{}/games/{id}", made.id);
    for game in [second, first, second] {
        let _: Collection = app.ok(Method::PUT, &games_of(game), Value::Null).await;
    }
    let (status, _) = app
        .send(Method::PUT, &games_of(999_999), Body::empty())
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let library = app.library().await;
    assert_eq!(library.collections.len(), 1);
    assert_eq!(library.collections[0].game_ids, [second, first]);

    let renamed: Collection = app
        .ok(
            Method::PUT,
            &format!("/api/collections/{}", made.id),
            json!({ "name": "Survival horror" }),
        )
        .await;
    assert_eq!(renamed.game_ids, [second, first]);
    let out: Collection = app.ok(Method::DELETE, &games_of(second), Value::Null).await;
    assert_eq!(out.game_ids, [first]);

    // A game removed from the catalogue leaves its collections.
    let (status, _) = app
        .send(
            Method::DELETE,
            &format!("/api/games/{first}"),
            Body::empty(),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(app.library().await.collections[0].game_ids.is_empty());

    // Deleting a collection leaves its games in the catalogue.
    let _: Collection = app.ok(Method::PUT, &games_of(second), Value::Null).await;
    let (status, _) = app
        .send(
            Method::DELETE,
            &format!("/api/collections/{}", made.id),
            Body::empty(),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let library = app.library().await;
    assert!(library.collections.is_empty());
    assert!(library.games.iter().any(|game| game.id == second));
}

#[tokio::test]
async fn the_queue_of_what_to_play_next_keeps_the_order_given() {
    let app = TestApp::new().await;
    app.seed().await;
    let games: Vec<i64> = app.library().await.games.iter().map(|g| g.id).collect();
    let (a, b, c) = (games[0], games[1], games[2]);
    assert!(app.library().await.up_next.is_empty());

    let order: Vec<i64> = app.ok(Method::PUT, "/api/up-next", json!([c, a, b])).await;
    assert_eq!(order, [c, a, b]);
    let order: Vec<i64> = app.ok(Method::PUT, "/api/up-next", json!([a, c])).await;
    assert_eq!(order, [a, c]);
    assert_eq!(app.library().await.up_next, [a, c]);

    for refused in [json!([a, a]), json!([a, 999_999])] {
        let (status, _) = app
            .send(Method::PUT, "/api/up-next", refused.to_string().into())
            .await;
        assert!(status.is_client_error(), "{refused}");
    }
    assert_eq!(app.library().await.up_next, [a, c]);

    // A game removed from the catalogue leaves the queue.
    let (status, _) = app
        .send(Method::DELETE, &format!("/api/games/{a}"), Body::empty())
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(app.library().await.up_next, [c]);
}

#[tokio::test]
async fn the_gallery_names_the_files_of_the_user_in_the_order_they_came() {
    let app = TestApp::new().await;
    app.seed().await;
    let games = app.library().await.games;
    let (first, second) = (games[0].id, games[1].id);
    let app = &app;
    let add = |game: i64, hash: String, format: &str| {
        let body = json!({ "hash": hash, "format": format }).to_string();
        let uri = format!("/api/games/{game}/gallery");
        async move { app.send(Method::POST, &uri, body.into()).await }
    };
    let digest = |digit: &str| digit.repeat(64);
    for (hash, format) in [
        (digest("1"), "png"),
        (digest("f"), "jpg"),
        (digest("1"), "png"),
    ] {
        let (status, _) = add(first, hash, format).await;
        assert_eq!(status, StatusCode::CREATED);
    }
    // The same file in another game is one more image, and the store keeps it once.
    let (status, _) = add(second, digest("1"), "png").await;
    assert_eq!(status, StatusCode::CREATED);

    for (hash, format) in [
        (digest("1"), "bmp"),
        ("1".repeat(63), "png"),
        (digest("F"), "png"),
        ("../../x".into(), "png"),
    ] {
        let (status, _) = add(first, hash.clone(), format).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{hash}.{format}");
    }
    let (status, _) = add(999_999, digest("2"), "png").await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let gallery = app.library().await.gallery;
    let of_first: Vec<&GalleryImage> = gallery.iter().filter(|i| i.game_id == first).collect();
    assert_eq!(of_first.len(), 3);
    assert_eq!(of_first[1].file_name(), format!("{}.jpg", digest("f")));

    let uri = format!("/api/gallery/{}", of_first[1].id);
    let noted: GalleryImage = app
        .ok(
            Method::PUT,
            &uri,
            json!({ "note": "  Boss final, sem dano  " }),
        )
        .await;
    assert_eq!(noted.note, "Boss final, sem dano");
    assert_eq!(noted.added_at, of_first[1].added_at);
    let (status, _) = app
        .send(
            Method::PUT,
            "/api/gallery/999999",
            json!({ "note": "x" }).to_string().into(),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = app
        .send(
            Method::DELETE,
            &format!("/api/gallery/{}", of_first[0].id),
            Body::empty(),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = app
        .send(
            Method::DELETE,
            &format!("/api/gallery/{}", of_first[0].id),
            Body::empty(),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Its images leave with a game.
    let (status, _) = app
        .send(
            Method::DELETE,
            &format!("/api/games/{first}"),
            Body::empty(),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let gallery = app.library().await.gallery;
    assert_eq!(gallery.len(), 1);
    assert_eq!(gallery[0].game_id, second);
}

/// A backup and a catalogue as each released version wrote them, made by that version itself and
/// kept in `tests/fixtures/<tag>`: whatever changes later, they must still come back whole. A new
/// one is made when the shape of a backup or of the database changes, with [`write_fixture`].
const RELEASED: [(&str, &str, &str); 5] = [
    (
        "v0.17.0",
        include_str!("fixtures/v0.17.0/backup.json"),
        include_str!("fixtures/v0.17.0/catalogue.sql"),
    ),
    (
        "v0.18.0",
        include_str!("fixtures/v0.18.0/backup.json"),
        include_str!("fixtures/v0.18.0/catalogue.sql"),
    ),
    (
        "v0.26.0",
        include_str!("fixtures/v0.26.0/backup.json"),
        include_str!("fixtures/v0.26.0/catalogue.sql"),
    ),
    (
        "v0.27.0",
        include_str!("fixtures/v0.27.0/backup.json"),
        include_str!("fixtures/v0.27.0/catalogue.sql"),
    ),
    (
        "v0.30.1",
        include_str!("fixtures/v0.30.1/backup.json"),
        include_str!("fixtures/v0.30.1/catalogue.sql"),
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
    for kind in ["anime", "manga", "collections"] {
        let written = written[kind].as_array().map_or(0, Vec::len);
        let restored = match kind {
            "anime" => restored.anime.len(),
            "manga" => restored.manga.len(),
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
    let image = |game_id: i64, hash: String| GalleryImage {
        id: 1,
        game_id,
        hash,
        format: "png".into(),
        added_at: backup.created_at,
        note: String::new(),
    };
    let mut image_without_game = backup.clone();
    image_without_game.gallery = vec![image(999_999, "a".repeat(64))];
    let mut image_without_file = backup.clone();
    image_without_file.gallery = vec![image(backup.games[0].id, "../secrets".into())];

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

#[tokio::test]
async fn a_check_tells_whether_a_service_works_and_new_keys_forget_how_it_went() {
    let app = TestApp::new().await;
    let summaries = || {
        Mock::given(method("GET"))
            .and(path("/steam_api/ISteamUser/GetPlayerSummaries/v2/"))
            .and(query_param("key", "steam-key"))
    };
    summaries()
        .respond_with(ResponseTemplate::new(403))
        .mount(&app.providers)
        .await;
    // A failure is an answer, not an error of the route.
    let health: Vec<ServiceHealth> = app
        .ok(Method::POST, "/api/integrations/health/steam", Value::Null)
        .await;
    let [steam] = health.as_slice() else {
        panic!("only Steam was asked: {health:?}");
    };
    assert_eq!(steam.service, Service::Steam);
    assert!(steam.is_failing());
    assert!(
        steam
            .error
            .as_deref()
            .is_some_and(|error| error.contains("403"))
    );

    app.providers.reset().await;
    summaries()
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "response": {
            "players": [{ "personaname": "marcus", "avatarfull": "https://avatars/steam.jpg" }]
        } })),
        )
        .mount(&app.providers)
        .await;
    let health: Vec<ServiceHealth> = app
        .ok(Method::POST, "/api/integrations/health/steam", Value::Null)
        .await;
    assert!(!health[0].is_failing() && health[0].worked_at.is_some());

    // Other keys for Steam: how the old ones went says nothing of them.
    let mut settings = ProviderSettings::default();
    settings.steam.api_key = "other-key".into();
    settings.steam.steam_id = "76561190000000002".into();
    app.backend.reconfigure(&settings).unwrap();
    let health: Vec<ServiceHealth> = app
        .ok(Method::GET, "/api/integrations/health", Value::Null)
        .await;
    assert!(health.is_empty());
    // A service without credentials cannot be asked.
    let (status, _) = app
        .send(
            Method::POST,
            "/api/integrations/health/deepl",
            Body::empty(),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn account_profiles_come_from_steam_and_playstation() {
    let app = TestApp::new().await;
    app.mock_psn().await;
    Mock::given(method("GET"))
        .and(path("/steam_api/ISteamUser/GetPlayerSummaries/v2/"))
        .and(query_param("key", "steam-key"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "response": {
            "players": [{ "personaname": "marcus", "avatarfull": "https://avatars/steam.jpg" }]
        } })),
        )
        .expect(1)
        .mount(&app.providers)
        .await;
    Mock::given(method("GET"))
        .and(path("/psn_account/v1/devices/accounts/me"))
        .and(has_header("authorization", "Bearer jwt"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "accountId": "123456789" })))
        .mount(&app.providers)
        .await;
    app.mock(
        "GET",
        "/psn_api/userProfile/v1/internal/users/123456789/profiles",
        json!({ "onlineId": "marcus_psn", "avatars": [
            { "size": "s", "url": "https://avatars/psn-s.png" },
            { "size": "xl", "url": "https://avatars/psn-xl.png" }
        ] }),
    )
    .await;

    let profiles: Vec<AccountProfile> = app
        .ok(Method::GET, "/api/accounts/profiles", Value::Null)
        .await;
    assert_eq!(
        profiles,
        [
            AccountProfile {
                platform: Platform::Steam,
                name: "marcus".into(),
                avatar_url: Some("https://avatars/steam.jpg".into()),
            },
            AccountProfile {
                platform: Platform::Playstation,
                name: "marcus_psn".into(),
                avatar_url: Some("https://avatars/psn-xl.png".into()),
            },
        ]
    );
    // Kept for a while: Steam is asked once.
    let _: Vec<AccountProfile> = app
        .ok(Method::GET, "/api/accounts/profiles", Value::Null)
        .await;
}

#[tokio::test]
async fn games_taken_off_a_wishlist_stop_being_wished_for() {
    let app = TestApp::new().await;
    let sync = "/api/platform-games/sync/steam";
    // Answers for one sync: what is owned, what is wished for and what the store describes.
    let steam = async |owned: &[i64], wished: &[i64], described: &[i64]| {
        let named = |ids: &[i64]| -> Vec<Value> {
            ids.iter()
                .map(|id| json!({ "appid": id, "name": format!("Game {id}") }))
                .collect()
        };
        app.providers.reset().await;
        app.mock_steam(json!(named(owned)), json!({ "items": named(wished) }))
            .await;
        app.mock(
            "GET",
            "/steam_api/IStoreBrowseService/GetItems/v1",
            json!({ "response": { "store_items": named(described) } }),
        )
        .await;
    };
    // Statuses in the catalogue, then the ids on the wishlist of the account.
    let wishes = async || {
        let library = app.library().await;
        let mut statuses: Vec<_> = library
            .games
            .iter()
            .map(|game| (game.data.title.clone(), game.data.status))
            .collect();
        statuses.sort_by(|a, b| a.0.cmp(&b.0));
        let mut listed: Vec<String> = library
            .platform_games
            .into_iter()
            .filter(|game| game.list == AccountList::Wishlist)
            .map(|game| game.external_id)
            .collect();
        listed.sort();
        let statuses: Vec<_> = statuses.into_iter().map(|(_, status)| status).collect();
        (statuses, listed)
    };
    const WISHED: Option<GameStatus> = Some(GameStatus::Wishlist);

    steam(&[1], &[2, 3, 4, 5], &[2, 3, 4, 5]).await;
    let _: Value = app.ok(Method::POST, sync, Value::Null).await;
    for (id, status) in [(2, "wishlist"), (3, "wishlist"), (4, "backlog")] {
        let _: Game = app
            .ok(
                Method::POST,
                "/api/platform-games/add",
                json!({ "platform": "steam", "external_id": id.to_string(), "status": status }),
            )
            .await;
    }

    // Still wished for, though the store says nothing about 2.
    steam(&[1], &[2, 3, 4, 5], &[3, 4, 5]).await;
    let _: Value = app.ok(Method::POST, sync, Value::Null).await;
    let backlog = Some(GameStatus::Backlog);
    let all = ["2", "3", "4", "5"].map(String::from).to_vec();
    assert_eq!(wishes().await, (vec![WISHED, WISHED, backlog], all.clone()));

    // Nobody asked for this sync, and Steam says the same of a wishlist it does not show.
    steam(&[1], &[], &[]).await;
    sync::all(&app.state).await;
    assert_eq!(wishes().await, (vec![WISHED, WISHED, backlog], all));

    // 2 was bought, 4 and 5 were taken off.
    steam(&[1, 2], &[3], &[3]).await;
    sync::all(&app.state).await;
    assert_eq!(
        wishes().await,
        (vec![None, WISHED, backlog], vec!["3".to_owned()])
    );

    steam(&[1, 2], &[], &[]).await;
    let _: Value = app.ok(Method::POST, sync, Value::Null).await;
    assert_eq!(wishes().await, (vec![None, None, backlog], vec![]));
    assert_eq!(app.library().await.games.len(), 3, "kept in the catalogue");
}

#[tokio::test]
async fn shows_a_steam_game_with_screenshots_and_reviews() {
    let app = TestApp::new().await;
    app.mock(
        "GET",
        "/steam_api/IStoreBrowseService/GetItems/v1",
        json!({ "response": { "store_items": [{
            "appid": 20, "name": "Wanted",
            "basic_info": { "short_description": "Um jogo.",
                "developers": [{ "name": "Studio" }], "publishers": [{ "name": "House" }] },
            "release": { "steam_release_date": 1733443200 },
            "reviews": { "summary_filtered": { "review_count": 431299, "percent_positive": 74,
                "review_score_label": "Bem positivas" } },
            "tags": [{ "tagid": 19, "weight": 5 }, { "tagid": 7, "weight": 2 }],
            "screenshots": {
                "all_ages_screenshots": [
                    { "filename": "steam/apps/20/a/ss_a.jpg?t=1", "ordinal": 1 },
                    { "filename": "steam/apps/20/c/ss_c.jpg?t=1", "ordinal": 3 }
                ],
                "mature_content_screenshots": [
                    { "filename": "steam/apps/20/b/ss_b.jpg?t=1", "ordinal": 2 }
                ]
            }
        }]}}),
    )
    .await;
    app.mock(
        "GET",
        "/steam_api/IStoreService/GetTagList/v1/",
        json!({ "response": { "tags": [{ "tagid": 19, "name": "Ação" }] } }),
    )
    .await;
    let game: Game = app
        .ok(
            Method::POST,
            "/api/games",
            json!({ "title": "Wanted", "steam_app_id": 20 }),
        )
        .await;
    let uri = format!("/api/games/{}/showcase", game.id);
    let showcase: Showcase = app.ok(Method::GET, &uri, Value::Null).await;
    assert_eq!(showcase.summary.as_deref(), Some("Um jogo."));
    assert_eq!(showcase.developers, ["Studio"]);
    assert_eq!(showcase.publishers, ["House"]);
    assert_eq!(showcase.tags, ["Ação"]);
    assert_eq!(showcase.release_date.unwrap().to_string(), "2024-12-06");
    let reviews = showcase.reviews.unwrap();
    assert_eq!(
        (
            reviews.label.as_str(),
            reviews.percent_positive,
            reviews.count
        ),
        ("Bem positivas", 74, 431_299)
    );
    let shots: Vec<(&str, bool)> = showcase
        .screenshots
        .iter()
        .map(|shot| (shot.url.rsplit('/').next().unwrap(), shot.explicit))
        .collect();
    assert_eq!(
        shots,
        [
            ("ss_a.jpg?t=1", false),
            ("ss_b.jpg?t=1", true),
            ("ss_c.jpg?t=1", false)
        ]
    );
    assert!(
        showcase.screenshots[0]
            .thumb_url
            .ends_with("/ss_a.600x338.jpg?t=1")
    );
}

#[tokio::test]
async fn says_the_languages_the_requirements_and_the_content_of_a_steam_game() {
    let app = TestApp::new().await;
    // One reply for the game and for its content, which are asked for apart.
    app.mock(
        "GET",
        "/steam_api/IStoreBrowseService/GetItems/v1",
        json!({ "response": { "store_items": [
            { "appid": 20, "name": "Wanted", "type": 0,
              "supported_languages": [
                { "elanguage": 0, "supported": true, "full_audio": true, "subtitles": true },
                { "elanguage": 22, "supported": true, "full_audio": false, "subtitles": true }
              ] },
            { "appid": 21, "name": "Wanted: Overture", "type": 4,
              "best_purchase_option": { "formatted_final_price": "R$124,95" } },
            { "appid": 22, "name": "Wanted Soundtrack", "type": 11 }
        ]}}),
    )
    .await;
    app.mock(
        "GET",
        "/steam_store/appdetails",
        json!({ "20": { "success": true, "data": {
            "dlc": [21, 22],
            "pc_requirements": {
                "minimum": "<strong>Mínimos:</strong><br><ul><li><strong>SO:</strong> Windows 10</li></ul>",
                "recommended": "<strong>Recomendados:</strong><br><ul><li><strong>Memória:</strong> 16 GB de RAM</li></ul>"
            }
        }}}),
    )
    .await;
    let game: Game = app
        .ok(
            Method::POST,
            "/api/games",
            json!({ "title": "Wanted", "steam_app_id": 20 }),
        )
        .await;
    let uri = format!("/api/games/{}/showcase", game.id);
    let showcase: Showcase = app.ok(Method::GET, &uri, Value::Null).await;
    let brazil = (showcase.languages.iter())
        .find(|language| language.tag == "pt-BR")
        .unwrap();
    assert!(brazil.interface && brazil.subtitles && !brazil.audio);
    let requirements = showcase.requirements.unwrap();
    assert_eq!(requirements.minimum[0].label.as_deref(), Some("SO"));
    assert_eq!(requirements.recommended[0].value, "16 GB de RAM");
    let content: Vec<(i64, &str, Option<&str>)> = showcase
        .dlcs
        .iter()
        .map(|dlc| (dlc.steam_app_id, dlc.name.as_str(), dlc.price.as_deref()))
        .collect();
    assert_eq!(content, [(21, "Wanted: Overture", Some("R$124,95"))]);
}

#[tokio::test]
async fn a_playstation_wish_gets_its_description_from_igdb() {
    let app = TestApp::new().await;
    app.mock_psn().await;
    for (operation, body) in [
        (
            "wcaRetrieveWishlist",
            json!({ "data": { "storeWishlist": [{ "id": "UP1-PPSA2_00-WANTED" }] } }),
        ),
        (
            "productRetrieveForMedia",
            json!({ "data": { "productRetrieve": { "name": "Wanted", "media": [
                { "type": "IMAGE", "role": "MASTER", "url": "https://image.example/m.png" },
                { "type": "IMAGE", "role": "SCREENSHOT", "url": "https://image.example/s.png" }
            ]}}}),
        ),
    ] {
        Mock::given(method("GET"))
            .and(path("/psn_store/op"))
            .and(query_param("operationName", operation))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&app.providers)
            .await;
    }
    let sync = "/api/platform-games/sync/playstation";
    let _: Value = app.ok(Method::POST, sync, Value::Null).await;
    app.mock(
        "POST",
        "/twitch/token",
        json!({ "access_token": "token", "expires_in": 3600 }),
    )
    .await;
    app.mock(
        "POST",
        "/igdb/games",
        json!([{ "id": 5, "name": "Wanted", "summary": "About",
                 "platforms": [{ "name": "PlayStation 5", "abbreviation": "PS5" }],
                 "involved_companies": [
                     { "company": { "name": "Studio" }, "developer": true },
                     { "company": { "name": "House" }, "publisher": true }
                 ],
                 "screenshots": [{ "image_id": "other" }] }]),
    )
    .await;
    let uri = "/api/platform-games/showcase?platform=playstation&external_id=UP1-PPSA2_00-WANTED";
    let showcase: Showcase = app.ok(Method::GET, uri, Value::Null).await;
    assert_eq!(showcase.summary.as_deref(), Some("About"));
    assert_eq!(showcase.developers, ["Studio"]);
    assert_eq!(showcase.publishers, ["House"]);
    let urls: Vec<&str> = showcase
        .screenshots
        .iter()
        .map(|shot| shot.url.as_str())
        .collect();
    assert_eq!(
        urls,
        ["https://image.example/s.png"],
        "the store comes first"
    );

    let unknown = "/api/platform-games/showcase?platform=steam&external_id=1";
    let (status, _) = app.send(Method::GET, unknown, Body::empty()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_visual_novel_flags_its_explicit_screenshots() {
    let app = TestApp::new().await;
    app.mock(
        "POST",
        "/vndb/vn",
        json!({ "results": [{
            "id": "v97", "title": "Saya no Uta", "description": "[b]Text[/b]",
            "screenshots": [
                { "url": "https://t.vndb.org/sf/1.jpg", "sexual": 0, "violence": 0.2,
                  "thumbnail": "https://t.vndb.org/sf.t/1.jpg" },
                { "url": "https://t.vndb.org/sf/2.jpg", "sexual": 2, "violence": 0,
                  "thumbnail": "https://t.vndb.org/sf.t/2.jpg" }
            ]
        }]}),
    )
    .await;
    let game: Game = app
        .ok(
            Method::POST,
            "/api/games",
            json!({ "title": "Saya no Uta", "vndb_id": "v97" }),
        )
        .await;
    let uri = format!("/api/games/{}/showcase", game.id);
    let showcase: Showcase = app.ok(Method::GET, &uri, Value::Null).await;
    assert_eq!(showcase.summary.as_deref(), Some("Text"));
    let shots = &showcase.screenshots;
    assert_eq!(shots[0].thumb_url, "https://t.vndb.org/sf.t/1.jpg");
    assert!(!shots[0].explicit && shots[1].explicit);
}

#[tokio::test]
async fn tells_which_friends_own_a_game_and_skips_private_profiles() {
    let app = TestApp::new().await;
    app.mock(
        "GET",
        "/steam_api/ISteamUser/GetFriendList/v1/",
        json!({ "friendslist": { "friends": [
            { "steamid": "1" }, { "steamid": "2" }, { "steamid": "3" }, { "steamid": "4" }
        ] } }),
    )
    .await;
    for (id, reply, status) in [
        (
            "1",
            json!({ "response": { "game_count": 2, "games": [
                { "appid": 10, "playtime_forever": 90 }, { "appid": 30, "playtime_forever": 5 }
            ] } }),
            200,
        ),
        // A profile that hides its games.
        ("2", json!({ "response": {} }), 200),
        (
            "3",
            json!({ "response": { "games": [{ "appid": 10, "playtime_forever": 600 }] } }),
            200,
        ),
        ("4", json!({}), 500),
    ] {
        Mock::given(method("GET"))
            .and(path("/steam_api/IPlayerService/GetOwnedGames/v1/"))
            .and(query_param("steamid", id))
            .respond_with(ResponseTemplate::new(status).set_body_json(reply))
            // Read once, then kept in memory; the one that failed is asked again.
            .expect(if status == 200 { 1 } else { 3 })
            .mount(&app.providers)
            .await;
    }
    Mock::given(method("GET"))
        .and(path("/steam_api/ISteamUser/GetPlayerSummaries/v2/"))
        .and(query_param("steamids", "1,3"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "response": { "players": [
                { "steamid": "1", "personaname": "Ana" },
                { "steamid": "3", "personaname": "Caio", "avatarfull": "https://a/c.jpg" }
            ] } })),
        )
        .mount(&app.providers)
        .await;
    Mock::given(method("GET"))
        .and(path("/steam_api/ISteamUser/GetPlayerSummaries/v2/"))
        .and(query_param("steamids", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({ "response": { "players": [{ "steamid": "1", "personaname": "Ana" }] } }),
        ))
        .mount(&app.providers)
        .await;

    let owners: Vec<FriendOwner> = app
        .ok(Method::GET, "/api/steam/apps/10/friends", Value::Null)
        .await;
    let owners: Vec<(&str, i64)> = owners
        .iter()
        .map(|owner| (owner.name.as_str(), owner.playtime_minutes))
        .collect();
    assert_eq!(owners, [("Caio", 600), ("Ana", 90)]);
    let owners: Vec<FriendOwner> = app
        .ok(Method::GET, "/api/steam/apps/30/friends", Value::Null)
        .await;
    assert_eq!(owners.len(), 1);
    let none: Vec<FriendOwner> = app
        .ok(Method::GET, "/api/steam/apps/99/friends", Value::Null)
        .await;
    assert!(none.is_empty());
}

#[tokio::test]
async fn shows_what_the_friends_are_doing() {
    let app = TestApp::new().await;
    app.mock_psn().await;
    app.mock(
        "GET",
        "/steam_api/ISteamUser/GetFriendList/v1/",
        json!({ "friendslist": { "friends": [
            { "steamid": "1" }, { "steamid": "2" }, { "steamid": "3" }
        ] } }),
    )
    .await;
    Mock::given(method("GET"))
        .and(path("/steam_api/ISteamUser/GetPlayerSummaries/v2/"))
        .and(query_param("steamids", "1,2,3"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "response": { "players": [
                { "steamid": "1", "personaname": "Ana", "personastate": 1,
                  "gameextrainfo": "Space Courier", "gameid": "20" },
                { "steamid": "2", "personaname": "Bia", "personastate": 3 },
                { "steamid": "3", "personaname": "Caio", "personastate": 0,
                  "lastlogoff": 1700000000 }
            ] } })),
        )
        .expect(1)
        .mount(&app.providers)
        .await;
    app.mock(
        "GET",
        "/psn_api/userProfile/v1/internal/users/me/friends",
        json!({ "friends": ["10", "11"], "totalItemCount": 2 }),
    )
    .await;
    Mock::given(method("GET"))
        .and(path(
            "/psn_api/userProfile/v2/internal/users/basicPresences",
        ))
        .and(query_param("accountIds", "10,11"))
        .and(has_header("authorization", "Bearer jwt"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "basicPresences": [
                { "accountId": "10", "availability": "unavailable",
                  "primaryPlatformInfo": { "onlineStatus": "offline", "platform": "PS4",
                                           "lastOnlineDate": "2025-04-06T18:36:00.377Z" } },
                { "accountId": "11", "availability": "availableToPlay",
                  "primaryPlatformInfo": { "onlineStatus": "online", "platform": "ps5" },
                  "gameTitleInfoList": [{ "npTitleId": "CUSA1_00", "titleName": "Rust" }] }
            ] })),
        )
        .mount(&app.providers)
        .await;
    for (id, name) in [("10", "davi_psn"), ("11", "eva_psn")] {
        app.mock(
            "GET",
            &format!("/psn_api/userProfile/v1/internal/users/{id}/profiles"),
            json!({ "onlineId": name, "avatars": [] }),
        )
        .await;
    }

    let uri = "/api/accounts/friends";
    let accounts: Vec<AccountFriends> = app.ok(Method::GET, uri, Value::Null).await;
    let [steam, playstation] = &accounts[..] else {
        panic!("two accounts: {accounts:?}");
    };
    assert_eq!((&steam.problem, &playstation.problem), (&None, &None));
    let doing = |account: &AccountFriends| -> Vec<(String, Presence, Option<String>)> {
        let friends = account.friends.iter().cloned();
        friends
            .map(|f| (f.name, f.presence, f.game.map(|game| game.name)))
            .collect()
    };
    assert_eq!(
        doing(steam),
        [
            ("Ana".into(), Presence::Online, Some("Space Courier".into())),
            ("Bia".into(), Presence::Away, None),
            ("Caio".into(), Presence::Offline, None),
        ]
    );
    let game = steam.friends[0].game.as_ref().unwrap();
    assert_eq!(game.steam_app_id, Some(20));
    assert!(steam.friends[2].last_seen.is_some());
    assert_eq!(
        doing(playstation),
        [
            ("eva_psn".into(), Presence::Online, Some("Rust".into())),
            ("davi_psn".into(), Presence::Offline, None),
        ]
    );
    assert_eq!(playstation.friends[0].system.as_deref(), Some("PS5"));

    // Kept for a while: Steam is asked once.
    let again: Vec<AccountFriends> = app.ok(Method::GET, uri, Value::Null).await;
    assert_eq!(again, accounts);
}

#[tokio::test]
async fn tells_which_playstation_friends_played_a_game() {
    let app = TestApp::new().await;
    app.mock_psn().await;
    app.mock(
        "GET",
        "/psn_api/userProfile/v1/internal/users/me/friends",
        json!({ "friends": ["10", "11", "12"], "totalItemCount": 3 }),
    )
    .await;
    // 10 got far, 11 never played it, and 12 does not show its trophies.
    for (id, reply) in [
        (
            "10",
            json!({ "titles": [{ "npTitleId": "PPSA1_00",
            "trophyTitles": [{ "npCommunicationId": "NPWR1_00", "progress": 64 }] }] }),
        ),
        (
            "11",
            json!({ "titles": [{ "npTitleId": "PPSA1_00", "trophyTitles": [] }] }),
        ),
    ] {
        Mock::given(method("GET"))
            .and(path(format!(
                "/psn_api/trophy/v1/users/{id}/titles/trophyTitles"
            )))
            .and(query_param("npTitleIds", "PPSA1_00"))
            .respond_with(ResponseTemplate::new(200).set_body_json(reply))
            .expect(1)
            .mount(&app.providers)
            .await;
    }
    Mock::given(method("GET"))
        .and(path("/psn_api/trophy/v1/users/12/titles/trophyTitles"))
        .respond_with(ResponseTemplate::new(403))
        .mount(&app.providers)
        .await;
    app.mock(
        "GET",
        "/psn_api/userProfile/v1/internal/users/10/profiles",
        json!({ "onlineId": "davi_psn", "avatars": [] }),
    )
    .await;

    let uri = "/api/playstation/titles/PPSA1_00/friends";
    let friends: Vec<FriendOwner> = app.ok(Method::GET, uri, Value::Null).await;
    let found: Vec<(&str, Platform, Option<u8>)> = friends
        .iter()
        .map(|friend| {
            (
                friend.name.as_str(),
                friend.platform,
                friend.trophy_progress,
            )
        })
        .collect();
    assert_eq!(found, [("davi_psn", Platform::Playstation, Some(64))]);

    // Kept for a while: each friend is asked once.
    let again: Vec<FriendOwner> = app.ok(Method::GET, uri, Value::Null).await;
    assert_eq!(again, friends);
}

#[tokio::test]
async fn asks_playstation_about_a_limited_number_of_friends() {
    let app = TestApp::new().await;
    app.mock_psn().await;
    let ids: Vec<String> = (1000..1160).map(|id| id.to_string()).collect();
    app.mock(
        "GET",
        "/psn_api/userProfile/v1/internal/users/me/friends",
        json!({ "friends": ids, "totalItemCount": ids.len() }),
    )
    .await;
    Mock::given(method("GET"))
        .and(wiremock::matchers::path_regex(
            "^/psn_api/trophy/v1/users/1[0-9]{3}/titles/trophyTitles$",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "titles": [] })))
        .expect(150)
        .mount(&app.providers)
        .await;

    // Sony blocks who asks too much: the second game finds no room left.
    for title in ["PPSA1_00", "PPSA2_00"] {
        let uri = format!("/api/playstation/titles/{title}/friends");
        let friends: Vec<FriendOwner> = app.ok(Method::GET, &uri, Value::Null).await;
        assert!(friends.is_empty());
    }
}

#[tokio::test]
async fn says_why_the_friends_of_an_account_are_missing() {
    let app = TestApp::new().await;
    Mock::given(method("GET"))
        .and(path("/steam_api/ISteamUser/GetFriendList/v1/"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&app.providers)
        .await;
    Mock::given(method("GET"))
        .and(path("/psn_auth/authorize"))
        .respond_with(ResponseTemplate::new(302).insert_header(
            "location",
            "com.scee.psxandroid.scecompcall://redirect/?error=login_required",
        ))
        .mount(&app.providers)
        .await;
    let accounts: Vec<AccountFriends> = app
        .ok(Method::GET, "/api/accounts/friends", Value::Null)
        .await;
    let problems: Vec<_> = accounts.into_iter().map(|a| a.problem).collect();
    assert_eq!(
        problems,
        [
            Some(FriendsProblem::PrivateList),
            Some(FriendsProblem::Expired)
        ]
    );
}

const KNIGHT: &str = "A knight explores a ruined kingdom.";
const CAVALEIRO: &str = "Um cavaleiro explora um reino em ruínas.";

#[tokio::test]
async fn translates_a_text_once_and_only_when_asked() {
    let app = TestApp::new().await;
    Mock::given(method("POST"))
        .and(path("/deepl/v2/translate"))
        .and(has_header("Authorization", "DeepL-Auth-Key deepl-key:fx"))
        .and(body_partial_json(
            json!({ "text": [KNIGHT], "target_lang": "PT-BR" }),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "translations": [{ "detected_source_language": "EN", "text": CAVALEIRO }]
        })))
        .expect(1)
        .mount(&app.providers)
        .await;
    let uri = "/api/translations";
    let cached_only = json!({ "text": KNIGHT, "cached_only": true });

    let before: Option<Translation> = app.ok(Method::POST, uri, cached_only.clone()).await;
    assert_eq!(before, None, "nothing goes to DeepL until the user asks");

    let asked = json!({ "text": format!("  {KNIGHT}\n") });
    for body in [asked.clone(), asked, cached_only] {
        let translated: Option<Translation> = app.ok(Method::POST, uri, body).await;
        assert_eq!(
            translated.map(|found| found.text).as_deref(),
            Some(CAVALEIRO)
        );
    }
}

#[tokio::test]
async fn keeps_nothing_when_the_translation_fails() {
    let app = TestApp::new().await;
    Mock::given(method("POST"))
        .and(path("/deepl/v2/translate"))
        .respond_with(ResponseTemplate::new(456))
        .mount(&app.providers)
        .await;
    let uri = "/api/translations";
    let body = json!({ "text": KNIGHT }).to_string();
    let (status, reply) = app.send(Method::POST, uri, body.into()).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    let reply = String::from_utf8_lossy(&reply);
    assert!(reply.contains("quota"), "{reply}");
    assert!(!reply.contains("deepl-key"), "{reply}");

    let cached_only = json!({ "text": KNIGHT, "cached_only": true });
    let kept: Option<Translation> = app.ok(Method::POST, uri, cached_only).await;
    assert_eq!(kept, None);

    let app = TestApp::with_credentials(Credentials::default()).await;
    let body = json!({ "text": KNIGHT }).to_string();
    let (status, reply) = app.send(Method::POST, uri, body.into()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(String::from_utf8_lossy(&reply).contains("DeepL is not configured"));
}

#[tokio::test]
async fn draws_the_page_with_the_art_of_steam_and_steamgriddb() {
    let app = TestApp::new().await;
    // Its own banner, and no logo.
    app.mock(
        "GET",
        "/steam_api/IStoreBrowseService/GetItems/v1",
        json!({ "response": { "store_items": [{
            "appid": 10, "name": "Control", "type": 0,
            "assets": {
                "asset_url_format": "steam/apps/10/${FILENAME}?t=1",
                "library_hero": "library_hero.jpg"
            }
        }]}}),
    )
    .await;
    Mock::given(method("GET"))
        .and(path("/steamgriddb/logos/steam/10"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [
            { "url": "https://cdn/nsfw.png", "thumb": "https://cdn/t.png", "nsfw": true },
            { "url": "https://cdn/logo.png", "thumb": "https://cdn/t.png" }
        ]})))
        // Remembered from then on.
        .expect(1)
        .mount(&app.providers)
        .await;
    app.mock(
        "GET",
        "/steamgriddb/heroes/steam/10",
        json!({ "data": [{ "url": "https://cdn/hero.png", "thumb": "https://cdn/t.png" }] }),
    )
    .await;
    for _ in 0..2 {
        let uri = "/api/page-art?title=Control&steam_app_id=10";
        let art: PageArt = app.ok(Method::GET, uri, Value::Null).await;
        assert_eq!(art.logo_url.as_deref(), Some("https://cdn/logo.png"));
        let hero = art.hero_url.unwrap();
        assert!(
            hero.ends_with("steam/apps/10/library_hero.jpg?t=1"),
            "{hero}"
        );
    }
}

#[tokio::test]
async fn takes_the_logo_steam_has() {
    let app = TestApp::new().await;
    app.mock(
        "GET",
        "/steam_api/IStoreBrowseService/GetItems/v1",
        json!({ "response": { "store_items": [{
            "appid": 10, "name": "Control", "type": 0,
            "assets": {
                "asset_url_format": "steam/apps/10/${FILENAME}?t=1",
                "library_hero": "library_hero.jpg"
            }
        }]}}),
    )
    .await;
    app.mock("HEAD", "/steam_files/steam/apps/10/logo.png", Value::Null)
        .await;
    let uri = "/api/page-art?title=Control&steam_app_id=10";
    let art: PageArt = app.ok(Method::GET, uri, Value::Null).await;
    let logo = art.logo_url.unwrap();
    assert!(logo.starts_with("https://") && logo.ends_with("steam/apps/10/logo.png"));
}

#[tokio::test]
async fn keeps_where_the_logo_was_put() {
    let app = TestApp::new().await;
    let placed = |size: u8| {
        json!({ "title": "Control", "logo_url": "https://cdn/logo.png",
            "logo_place": { "position": "top_right", "size": size } })
    };
    let game: Game = app.ok(Method::POST, "/api/games", placed(140)).await;
    let place = LogoPlace {
        position: LogoPosition::TopRight,
        size: 140,
    };
    assert_eq!(game.data.logo_place, Some(place));
    let uri = format!("/api/games/{}", game.id);
    let game: Game = app.ok(Method::PUT, &uri, placed(60)).await;
    assert_eq!(game.data.logo_place.map(|place| place.size), Some(60));
    // A size the page could not draw.
    let body = Body::from(placed(20).to_string());
    let (status, _) = app.send(Method::PUT, &uri, body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let backup: Value = app.ok(Method::GET, "/api/backup", Value::Null).await;
    let (status, _) = app
        .send(Method::POST, "/api/restore", Body::from(backup.to_string()))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(app.library().await.games[0].data, game.data);
}

/// A release on VNDB whose box has these sides.
fn boxed(id: u32, sides: &[&str]) -> Value {
    let images: Vec<_> = (sides.iter())
        .map(|side| {
            json!({ "type": side, "url": format!("https://vndb/{id}-{side}.jpg"),
                "thumbnail": format!("https://vndb/t/{id}-{side}.jpg"), "dims": [567, 800],
                "sexual": 0, "violence": 0, "photo": false })
        })
        .collect();
    json!({ "id": format!("r{id}"), "vns": [{ "id": "v97" }], "images": images })
}

#[tokio::test]
async fn offers_the_boxes_of_a_novel_the_most_complete_first() {
    let app = TestApp::new().await;
    let game: Game = app
        .ok(
            Method::POST,
            "/api/games",
            json!({ "title": "Narcissu", "vndb_id": "v97" }),
        )
        .await;
    let mut explicit = boxed(3, &["pkgfront", "pkgside", "pkgback"]);
    explicit["images"][2]["sexual"] = json!(2);
    Mock::given(method("POST"))
        .and(path("/vndb/release"))
        .and(body_partial_json(
            json!({ "filters": ["vn", "=", ["id", "=", "v97"]] }),
        ))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "results": [
                boxed(1, &["pkgfront", "pkgback", "pkgmed", "dig"]),
                // One without a back is no box to turn around.
                boxed(2, &["pkgfront", "pkgside"]),
                explicit,
                boxed(4, &["pkgcontent", "pkgfront", "pkgside", "pkgback"]),
                boxed(5, &["pkgfront", "pkgside", "pkgback"]),
            ]})),
        )
        // Remembered from then on.
        .expect(1)
        .mount(&app.providers)
        .await;
    let previews: HashMap<i64, BoxArt> =
        app.ok(Method::GET, "/api/box-previews", Value::Null).await;
    assert!(previews.is_empty());
    let uri = format!("/api/games/{}/boxes?novel=v97", game.id);
    for _ in 0..2 {
        let boxes: Vec<BoxArt> = app.ok(Method::GET, &uri, Value::Null).await;
        let fronts: Vec<_> = boxes.iter().map(|art| art.front.url.as_str()).collect();
        let expected = [4, 5, 3, 1].map(|id| format!("https://vndb/{id}-pkgfront.jpg"));
        assert_eq!(fronts, expected);
        let back = boxes[0].back.as_ref().map(|side| side.url.as_str());
        assert_eq!(back, Some("https://vndb/4-pkgback.jpg"));
        let spine = boxes[0].spine.as_ref().map(|side| side.url.as_str());
        assert_eq!(spine, Some("https://vndb/4-pkgside.jpg"));
        assert!(boxes[2].back.as_ref().unwrap().explicit && boxes[3].spine.is_none());
        let cached: HashMap<i64, BoxArt> =
            app.ok(Method::GET, "/api/box-previews", Value::Null).await;
        assert_eq!(cached.get(&game.id), boxes.first());
    }
}

/// The file LaunchBox publishes, with these games, each with the front and the back of its box and
/// the disc that came in it.
fn metadata(games: &[(u32, &str, &str, u32)]) -> Vec<u8> {
    let mut entries = String::new();
    for (id, name, system, year) in games {
        entries += &format!(
            "<Game><Name>{name}</Name><ReleaseDate>{year}-01-31</ReleaseDate>\
             <DatabaseID>{id}</DatabaseID><Platform>{system}</Platform></Game>"
        );
    }
    for (id, ..) in games {
        for side in ["Front", "Back"] {
            entries += &format!(
                "<GameImage><DatabaseID>{id}</DatabaseID><FileName>{id}-{side}.jpg</FileName>\
                 <Type>Box - {side}</Type><Region>Europe</Region></GameImage>"
            );
        }
        entries += &format!(
            "<GameImage><DatabaseID>{id}</DatabaseID><FileName>{id}-Disc.png</FileName>\
             <Type>Disc</Type><Region>Europe</Region></GameImage>"
        );
    }
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    archive
        .start_file("Metadata.xml", SimpleFileOptions::default())
        .unwrap();
    write!(archive, "<LaunchBox>{entries}</LaunchBox>").unwrap();
    archive.finish().unwrap().into_inner()
}

#[tokio::test]
async fn counts_the_zip_with_and_without_a_length() {
    for chunked in [false, true] {
        let app = TestApp::new().await;
        let file = metadata(&[(1, "Control", "Windows", 2019)]);
        let size = file.len() as u64;
        let mut reply = ResponseTemplate::new(200).set_body_bytes(file);
        if chunked {
            reply = reply.insert_header("Transfer-Encoding", "chunked");
        }
        Mock::given(path("/launchbox/Metadata.zip"))
            .respond_with(reply)
            .mount(&app.providers)
            .await;
        // Watch may coalesce the last byte and the start of parsing in the same poll.
        let mut phases = Vec::new();
        app.state
            .integrations()
            .boxed_games(|phase| phases.push(phase))
            .await
            .unwrap();
        assert_eq!(phases.pop(), Some(BoxPhase::Reading));
        let total = (!chunked).then_some(size);
        assert_eq!(
            phases.pop(),
            Some(BoxPhase::Downloading {
                received: size,
                total
            })
        );
        assert_eq!(
            phases[0],
            BoxPhase::Downloading {
                received: 0,
                total: None
            }
        );
        assert!(
            phases
                .iter()
                .all(|phase| matches!(phase, BoxPhase::Downloading { .. }))
        );
    }
}

#[tokio::test]
async fn box_downloads_wait_for_opt_in_and_reuse_a_fresh_index() {
    use std::time::Duration;
    use tokio::time::timeout;
    let app = TestApp::with_credentials(Credentials::default()).await;
    Mock::given(path("/launchbox/Metadata.zip"))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(metadata(&[(1, "Control", "Windows", 2019)])),
        )
        .expect(1)
        .mount(&app.providers)
        .await;
    let mut read = app.backend.boxes_read();
    let task = tokio::spawn(app.backend.clone().run_syncs());
    assert!(
        timeout(Duration::from_millis(100), read.changed())
            .await
            .is_err()
    );
    assert!(app.providers.received_requests().await.unwrap().is_empty());
    let limit = Duration::from_secs(5);
    for _ in 0..2 {
        app.backend.enable_boxes(true);
        let ready = timeout(limit, read.wait_for(|i| i.phase == BoxPhase::Ready))
            .await
            .unwrap()
            .unwrap()
            .clone();
        assert!(ready.last_read.is_some());
        app.backend.enable_boxes(false);
        timeout(limit, read.wait_for(|i| i.phase == BoxPhase::Idle))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            app.state.db.launchbox_read_at().await.unwrap(),
            ready.last_read
        );
    }
    task.abort();
}

#[tokio::test]
async fn turning_boxes_off_cancels_the_download_in_progress() {
    use std::time::Duration;
    use tokio::time::timeout;
    let app = TestApp::with_credentials(Credentials::default()).await;
    Mock::given(path("/launchbox/Metadata.zip"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(30)))
        .mount(&app.providers)
        .await;
    let mut read = app.backend.boxes_read();
    app.backend.enable_boxes(true);
    let task = tokio::spawn(app.backend.clone().run_syncs());
    let limit = Duration::from_secs(5);
    timeout(
        limit,
        read.wait_for(|i| matches!(i.phase, BoxPhase::Downloading { .. })),
    )
    .await
    .unwrap()
    .unwrap();
    app.backend.enable_boxes(false);
    timeout(limit, read.wait_for(|i| i.phase == BoxPhase::Idle))
        .await
        .unwrap()
        .unwrap();
    assert!(app.state.db.launchbox_read_at().await.unwrap().is_none());
    task.abort();
}

#[tokio::test]
async fn reports_the_read_in_order_and_only_finishes_after_commit() {
    let app = TestApp::new().await;
    let file = metadata(&[(1, "Control", "Windows", 2019)]);
    Mock::given(path("/launchbox/Metadata.zip"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(file))
        .mount(&app.providers)
        .await;
    let mut read = app.backend.boxes_read();
    assert_eq!(read.borrow().phase, BoxPhase::Idle);
    let mut phases = Vec::new();
    let mut last_read = None;
    let watch = async {
        loop {
            read.changed().await.unwrap();
            let index = read.borrow_and_update().clone();
            if !matches!(index.phase, BoxPhase::Downloading { .. }) || phases.is_empty() {
                phases.push(index.phase);
            }
            if matches!(
                phases.last(),
                Some(BoxPhase::Ready | BoxPhase::Failed { .. })
            ) {
                last_read = index.last_read;
                break;
            }
        }
    };
    let ((), result) = tokio::join!(biased; watch, sync::boxes(&app.state));
    assert_eq!(result.unwrap(), Some(1));
    // A watch keeps only the latest value, so a phase that is followed at once by the next one may
    // never be seen (on CI, Writing was replaced by Ready before the watcher woke up). What must
    // hold is the order of those seen, and that the read ends ready.
    let step = |phase: &BoxPhase| match phase {
        BoxPhase::Downloading { .. } => 0,
        BoxPhase::Reading => 1,
        BoxPhase::Writing => 2,
        BoxPhase::Ready => 3,
        _ => usize::MAX,
    };
    let steps: Vec<_> = phases.iter().map(step).collect();
    assert!(
        steps.windows(2).all(|pair| pair[0] < pair[1]) && steps.last() == Some(&3),
        "{phases:?}"
    );
    // Ready carries the date the commit wrote: it is only said once the boxes are saved.
    let saved = app.state.db.launchbox_read_at().await.unwrap();
    assert!(saved.is_some());
    assert_eq!(last_read, saved);
}

#[tokio::test]
async fn reports_a_failed_box_index_without_marking_it_read() {
    for status in [503, 200] {
        let app = TestApp::new().await;
        Mock::given(path("/launchbox/Metadata.zip"))
            .respond_with(ResponseTemplate::new(status).set_body_string("not a zip"))
            .mount(&app.providers)
            .await;
        let error = sync::boxes(&app.state).await.unwrap_err();
        let index = app.backend.boxes_read().borrow().clone();
        let during = if status == 503 {
            sync::BoxStep::Downloading
        } else {
            sync::BoxStep::Reading
        };
        assert_eq!(
            index.phase,
            BoxPhase::Failed {
                during,
                error: error.to_string()
            }
        );
        assert_eq!(index.last_read, None);
        assert_eq!(app.state.db.launchbox_read_at().await.unwrap(), None);
    }
}

#[tokio::test]
async fn finds_the_box_of_a_game_by_its_title() {
    let app = TestApp::new().await;
    let file = metadata(&[
        (1, "Threshold", "Windows", 1981),
        (2, "Control", "Sony Playstation 4", 2019),
        (3, "Control", "Windows", 2019),
        (4, "God of War", "Sony Playstation 4", 2018),
        (5, "God of War", "Sony Playstation 2", 2005),
    ]);
    Mock::given(method("GET"))
        .and(path("/launchbox/Metadata.zip"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(file))
        // Good for a month.
        .expect(1)
        .mount(&app.providers)
        .await;
    let state = &app.state;
    let mut read = app.backend.boxes_read();
    assert_eq!(sync::boxes(state).await.unwrap(), Some(5));
    // Who waits for them hears of it, once.
    assert!(read.has_changed().unwrap());
    let index = read.borrow_and_update().clone();
    assert_eq!(index.phase, BoxPhase::Ready);
    assert!(index.last_read.is_some());
    assert_eq!(index.last_read, state.db.launchbox_read_at().await.unwrap());
    assert_eq!(sync::boxes(state).await.unwrap(), None);
    assert!(!read.has_changed().unwrap());

    for (title, system, released, expected) in [
        ("Control", "PC", "2019-08-27", vec![3, 2]),
        ("Control", "PS4", "2019-08-27", vec![2, 3]),
        ("God of War (2018)", "PC", "2018-04-20", vec![4]),
        // Of its own system, whenever it says it came out.
        ("God of War", "PS2", "2005-03-22", vec![5]),
        // Another game, forty years older.
        ("Threshold", "PC", "2024-11-19", vec![]),
        ("Hades", "PC", "2020-09-17", vec![]),
        ("Control | Control", "PS4", "2019-08-27", vec![2, 3]),
    ] {
        let game = json!({ "title": title, "platform": system, "release_date": released });
        let game: Game = app.ok(Method::POST, "/api/games", game).await;
        let previews: HashMap<i64, BoxArt> =
            app.ok(Method::GET, "/api/box-previews", Value::Null).await;
        let uri = format!("/api/games/{}/boxes", game.id);
        let boxes: Vec<BoxArt> = app.ok(Method::GET, &uri, Value::Null).await;
        assert_eq!(previews.get(&game.id), boxes.first(), "{title} {system}");
        let discs: Vec<_> = (boxes.iter())
            .map(|art| art.disc.as_ref().map(|disc| disc.url.clone()))
            .collect();
        let fronts: Vec<_> = boxes.into_iter().map(|art| art.front.url).collect();
        let image = |id: &u32, side: &str| format!("https://images.launchbox-app.com/{id}-{side}");
        let expected_fronts: Vec<_> = expected.iter().map(|id| image(id, "Front.jpg")).collect();
        assert_eq!(fronts, expected_fronts, "{title} {system}");
        let expected_discs: Vec<_> = expected
            .iter()
            .map(|id| Some(image(id, "Disc.png")))
            .collect();
        assert_eq!(discs, expected_discs, "{title} {system}");
    }
}

#[tokio::test]
async fn keeps_the_box_the_user_chose() {
    let app = TestApp::new().await;
    let with = |back: &str| {
        json!({ "title": "Control", "box_art": {
            "front": { "url": "https://cdn/front.jpg" },
            "back": { "url": back, "explicit": true },
            "system": "PS4",
        }})
    };
    let game: Game = app
        .ok(Method::POST, "/api/games", with("https://cdn/a.jpg"))
        .await;
    let uri = format!("/api/games/{}", game.id);
    let game: Game = app.ok(Method::PUT, &uri, with("https://cdn/b.jpg")).await;
    let art = game.data.box_art.clone().unwrap();
    let back = art.back.unwrap();
    assert!(back.explicit && back.url == "https://cdn/b.jpg");
    assert!(art.spine.is_none());
    let body = Body::from(with("http://cdn/b.jpg").to_string());
    let (status, _) = app.send(Method::PUT, &uri, body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let backup: Value = app.ok(Method::GET, "/api/backup", Value::Null).await;
    let (status, _) = app
        .send(Method::POST, "/api/restore", Body::from(backup.to_string()))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(app.library().await.games[0].data, game.data);
}

#[tokio::test]
async fn lists_what_a_steam_game_announced() {
    let app = TestApp::new().await;
    app.mock(
        "GET",
        "/steam_site/events/ajaxgetpartnereventspageable/",
        json!({ "events": [
            { "gid": "1", "clan_steamid": "103582791471145455", "event_name": "Hotfix",
              "event_type": 12, "rtime32_start_time": 100, "jsondata": "",
              "announcement_body": { "headline": "Hotfix 2", "body": "", "posttime": 100 } },
            { "gid": "2", "clan_steamid": "103582791471145455", "event_name": "Update",
              "event_type": 13, "rtime32_start_time": 200,
              "jsondata": "{\"localized_capsule_image\":[\"abc.jpg\",null]}",
              "announcement_body": { "headline": "", "body": "[p]New [b]map[/b][/p]", "posttime": 0 } }
        ]}),
    )
    .await;
    let news: Vec<NewsItem> = app
        .ok(Method::GET, "/api/steam/apps/10/news", Value::Null)
        .await;
    assert_eq!(news[0].title, "Update");
    assert_eq!(news[0].kind, NewsKind::Update);
    assert_eq!(news[0].summary.as_deref(), Some("New map"));
    let image = news[0].image_url.as_deref().unwrap();
    assert!(
        image.ends_with("/images/41624047/abc_400x225.jpg"),
        "{image}"
    );
    assert!(news[0].url.ends_with("/news/app/10/view/2"));
    assert_eq!(news[1].title, "Hotfix 2");
    assert_eq!(news[1].image_url, None);
}

#[tokio::test]
async fn keeps_how_the_game_is_had_through_edits_and_backups() {
    let app = TestApp::new().await;
    let game = json!({ "title": "Okami", "medium": "physical" });
    let game: Game = app.ok(Method::POST, "/api/games", game).await;
    assert_eq!(game.data.medium, Some(uroboros_shared::Medium::Physical));
    let mut input = game.data.clone();
    input.medium = Some(uroboros_shared::Medium::Borrowed);
    let uri = format!("/api/games/{}", game.id);
    let edited: Game = app.ok(Method::PUT, &uri, json!(input)).await;
    assert_eq!(edited.data.medium, Some(uroboros_shared::Medium::Borrowed));

    let backup: Value = app.ok(Method::GET, "/api/backup", Value::Null).await;
    let (status, _) = app
        .send(Method::POST, "/api/restore", Body::from(backup.to_string()))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let library = app.library().await;
    assert_eq!(
        library.games[0].data.medium,
        Some(uroboros_shared::Medium::Borrowed)
    );
}

#[tokio::test]
async fn clears_only_what_was_written() {
    let app = TestApp::new().await;
    let game = json!({ "title": "God of War", "platform": "PS2", "notes": "Comprar" });
    let game: Game = app.ok(Method::POST, "/api/games", game).await;
    let entry = json!({
        "game_id": game.id, "platform": "PS2", "played_on": " PC ", "notes": "Bom", "rating": 9,
        "completion": "full",
    });
    let entry: FinishedEntry = app.ok(Method::POST, "/api/finished", entry).await;
    assert_eq!(entry.data.played_on.as_deref(), Some("PC"));
    assert_eq!(
        entry.data.completion,
        Some(uroboros_shared::Completion::Full)
    );

    let clear = async |uri| {
        let (status, _) = app.send(Method::DELETE, uri, Body::empty()).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        app.library().await
    };
    let library = clear("/api/finished/notes").await;
    let mut expected = entry.data.clone();
    expected.notes.clear();
    assert_eq!(library.finished[0].data, expected);
    assert_eq!(library.games[0].data.notes, "Comprar");
    let library = clear("/api/games/notes").await;
    assert_eq!(library.games[0].data.notes, "");
    assert_eq!(library.finished[0].data, expected);

    let backup: Value = app.ok(Method::GET, "/api/backup", Value::Null).await;
    let body = Body::from(backup.to_string());
    let (status, _) = app.send(Method::POST, "/api/restore", body).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(app.library().await.finished[0].data, expected);
}

#[tokio::test]
async fn gametdb_uses_the_right_platform_and_only_after_opt_in() {
    let app = TestApp::with_credentials(Credentials::default()).await;
    let game: Game = app
        .ok(
            Method::POST,
            "/api/games",
            json!({"title":"Super Mario Sunshine","platform":"GC"}),
        )
        .await;
    Mock::given(method("GET")).and(path("/gametdb/wiitdb.txt")).and(query_param("LANG","EN"))
        .respond_with(ResponseTemplate::new(200).set_body_string("RMGE01 = Super Mario Sunshine\r\nGMSE01 = Super Mario Sunshine\r\nGMSP01 = Super Mario Sunshine\r\n"))
        .expect(1).mount(&app.providers).await;
    for kind in ["cover", "disc"] {
        Mock::given(method("HEAD"))
            .and(path(format!("/gametdb-art/wii/{kind}/US/GMSE01.png")))
            .respond_with(ResponseTemplate::new(200).insert_header("Content-Type", "image/png"))
            .expect(1)
            .mount(&app.providers)
            .await;
    }
    assert!(app.backend.additional_boxes(game.id).await.is_empty());
    assert!(app.providers.received_requests().await.unwrap().is_empty());
    app.backend.enable_boxes(true);
    let boxes = app.backend.additional_boxes(game.id).await;
    assert_eq!(boxes.len(), 1);
    assert_eq!(
        boxes[0].front.url,
        "https://art.gametdb.com/wii/cover/US/GMSE01.png"
    );
    assert_eq!(
        boxes[0].disc.as_ref().unwrap().url,
        "https://art.gametdb.com/wii/disc/US/GMSE01.png"
    );
    assert_eq!(boxes, app.backend.additional_boxes(game.id).await);
    assert_eq!(app.providers.received_requests().await.unwrap().len(), 3);
    app.backend.enable_boxes(false);
    assert!(app.backend.additional_boxes(game.id).await.is_empty());
}

/// An anime as AniList's GraphQL API describes it.
fn anilist_media(id: i64, english: Option<&str>, romaji: &str) -> Value {
    json!({
        "id": id, "idMal": id + 1000, "format": "TV", "episodes": 28, "season": "FALL",
        "seasonYear": 2023, "genres": ["Adventure", "Drama"], "isAdult": false,
        "bannerImage": "https://s4.anilist.co/banner.jpg", "synonyms": ["Frieren"],
        "title": { "romaji": romaji, "english": english, "native": "葬送のフリーレン" },
        "startDate": { "year": 2023, "month": 9, "day": 29 },
        "studios": { "nodes": [{ "name": "Madhouse" }] },
        "description": "After the party <i>defeated</i> the Demon King...<br>\n<br>\n(Source: Crunchyroll)",
        "coverImage": { "extraLarge": "https://s4.anilist.co/xl.jpg", "large": "https://s4.anilist.co/l.jpg" },
        "nextAiringEpisode": { "episode": 5, "airingAt": 1798761600 }
    })
}

#[tokio::test]
async fn anime_are_looked_up_on_anilist_without_a_key() {
    let app = TestApp::with_credentials(Credentials::default()).await;
    let frieren = anilist_media(
        154587,
        Some("Frieren: Beyond Journey's End"),
        "Sousou no Frieren",
    );
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .and(body_string_contains("Page"))
        .and(body_partial_json(json!({ "variables": { "search": "frieren" } })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": { "Page": { "media": [frieren.clone(), anilist_media(1, None, "Only Romaji")] } }
        })))
        .mount(&app.providers)
        .await;
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .and(body_partial_json(json!({ "variables": { "id": 154587 } })))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "data": { "Media": frieren } })),
        )
        .mount(&app.providers)
        .await;
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .and(body_partial_json(json!({ "variables": { "id": 9 } })))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({
            "data": { "Media": null }, "errors": [{ "message": "Not Found.", "status": 404 }]
        })))
        .mount(&app.providers)
        .await;

    let found: Vec<AnimeResult> = app
        .ok(
            Method::GET,
            "/api/anime/search?q=%20frieren%20",
            Value::Null,
        )
        .await;
    assert_eq!(found.len(), 2);
    let first = &found[0];
    assert_eq!(first.title, "Frieren: Beyond Journey's End");
    assert_eq!(first.title_romaji.as_deref(), Some("Sousou no Frieren"));
    assert_eq!(
        (first.anilist_id, first.mal_id),
        (Some(154587), Some(155587))
    );
    assert_eq!(first.source, MediaSource::Anilist);
    assert_eq!(first.format, Some(AnimeFormat::Tv));
    assert_eq!(
        (first.season, first.season_year),
        (Some(AnimeSeason::Fall), Some(2023))
    );
    assert_eq!(first.aired_on, "2023-09-29".parse().ok());
    assert_eq!(first.studio.as_deref(), Some("Madhouse"));
    assert_eq!(
        first.cover_url.as_deref(),
        Some("https://s4.anilist.co/xl.jpg")
    );
    assert_eq!(
        first.summary.as_deref(),
        Some("After the party defeated the Demon King...\n\n(Source: Crunchyroll)")
    );
    // Without an English title, the romaji is the title and is not repeated.
    assert_eq!(found[1].title, "Only Romaji");
    assert_eq!(found[1].title_romaji, None);

    let one: AnimeResult = app
        .ok(Method::GET, "/api/anime/anilist/154587", Value::Null)
        .await;
    assert_eq!(&one, first);
    let (status, _) = app
        .send(Method::GET, "/api/anime/anilist/9", Body::empty())
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let empty: Vec<AnimeResult> = app
        .ok(Method::GET, "/api/anime/search?q=%20", Value::Null)
        .await;
    assert!(empty.is_empty());
}

/// As domain rule 1 for games: watching an anime to its end is recorded only by the user.
#[tokio::test]
async fn anime_are_added_by_hand_and_watched_ones_are_recorded_explicitly() {
    let app = TestApp::new().await;
    let result: AnimeResult = serde_json::from_value(json!({
        "anilist_id": 154587, "mal_id": 52991, "title": "Frieren", "title_romaji": "Sousou no Frieren",
        "title_native": null, "format": "tv", "episodes": 28, "season": "fall", "season_year": 2023,
        "aired_on": "2023-09-29", "studio": "Madhouse", "genres": ["Drama"], "summary": null,
        "cover_url": "https://s4.anilist.co/xl.jpg", "banner_url": null, "next_episode": null
    }))
    .unwrap();
    let mut input = result.input();
    input.status = Some(AnimeStatus::Watching);
    input.started_on = "2026-11-01".parse().ok();
    let frieren: Anime = app.ok(Method::POST, "/api/anime", json!(input)).await;
    assert_eq!(frieren.data.anilist_id, Some(154587));
    assert_eq!(frieren.data.progress, 0);

    // Counting episodes is an edit of the whole anime, as for a game.
    input.progress = 12;
    let uri = format!("/api/anime/{}", frieren.id);
    let counted: Anime = app.ok(Method::PUT, &uri, json!(input)).await;
    assert_eq!(counted.data.progress, 12);

    let mut too_far = input.clone();
    too_far.progress = 29;
    let mut no_episodes = input.clone();
    no_episodes.episodes = Some(0);
    let mut bare = input.clone();
    bare.anilist_id = None;
    bare.cover_url = Some("http://insecure/cover.jpg".into());
    for (verb, uri, body) in [
        (Method::PUT, uri.as_str(), json!(too_far)),
        (Method::PUT, uri.as_str(), json!(no_episodes)),
        (Method::POST, "/api/anime", json!(bare)),
        (Method::POST, "/api/anime", json!({ "title": " " })),
        // Already in the catalogue.
        (Method::POST, "/api/anime", json!(input)),
        (
            Method::POST,
            "/api/watched",
            json!({ "anime_id": frieren.id, "rating": 0 }),
        ),
        (
            Method::POST,
            "/api/watched",
            json!({ "anime_id": frieren.id, "started_on": "2026-02-01", "finished_on": "2026-01-01" }),
        ),
    ] {
        let (status, _) = app.send(verb, uri, Body::from(body.to_string())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    let (status, _) = app
        .send(
            Method::POST,
            "/api/watched",
            Body::from(json!({ "anime_id": 999 }).to_string()),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let watched: WatchEntry = app
        .ok(
            Method::POST,
            "/api/watched",
            json!({ "anime_id": frieren.id, "started_on": "2026-11-01",
                    "finished_on": "2026-12-10", "rating": 10, "notes": "Obra-prima" }),
        )
        .await;
    let library = app.library().await;
    assert_eq!(library.watched, std::slice::from_ref(&watched));
    let after = &library.anime[0];
    // Done with it: it stands nowhere and its count starts over.
    assert_eq!(
        (
            after.data.status,
            after.data.started_on,
            after.data.progress
        ),
        (None, None, 0)
    );
    let rated: WatchEntry = app
        .ok(
            Method::PUT,
            &format!("/api/watched/{}", watched.id),
            json!({ "anime_id": frieren.id, "rating": 9 }),
        )
        .await;
    assert_eq!(rated.data.rating, Some(9));
    // Its game rows are untouched by the anime.
    assert!(library.games.is_empty() && library.finished.is_empty());

    let (status, _) = app.send(Method::DELETE, &uri, Body::empty()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let library = app.library().await;
    assert!(library.anime.is_empty() && library.watched.is_empty());
}

#[tokio::test]
async fn anime_round_trip_through_a_backup() {
    let app = TestApp::new().await;
    app.seed().await;
    let anime: Anime = app
        .ok(
            Method::POST,
            "/api/anime",
            json!({ "title": "Mushishi", "status": "planning", "episodes": 26, "anilist_id": 457,
                    "genres": ["Mystery"], "notes": "Calmo" }),
        )
        .await;
    let _: Anime = app
        .ok(
            Method::POST,
            "/api/anime",
            json!({ "title": "Sem AniList" }),
        )
        .await;
    let _: WatchEntry = app
        .ok(
            Method::POST,
            "/api/watched",
            json!({ "anime_id": anime.id, "finished_on": "2025-08-01", "rating": 8 }),
        )
        .await;
    let backup: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    assert_eq!(backup.version, 6);
    assert_eq!((backup.anime.len(), backup.watched.len()), (2, 1));

    let other = TestApp::new().await;
    let body = serde_json::to_string(&backup).unwrap();
    let (status, _) = other.send(Method::POST, "/api/restore", body.into()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let mut restored: Backup = other.ok(Method::GET, "/api/backup", Value::Null).await;
    restored.created_at = backup.created_at;
    assert_eq!(restored, backup);

    // A backup from before the anime still restores, with none.
    let mut old = serde_json::to_value(&backup).unwrap();
    let fields = old.as_object_mut().unwrap();
    fields.remove("anime");
    fields.remove("watched");
    fields.insert("version".into(), json!(5));
    let (status, _) = other
        .send(Method::POST, "/api/restore", old.to_string().into())
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(other.library().await.anime.is_empty());

    // A watch of an anime the backup does not have is refused, and nothing changes.
    let mut broken = backup.clone();
    broken.watched[0].data.anime_id = 999;
    let body = serde_json::to_string(&broken).unwrap();
    let (status, _) = other.send(Method::POST, "/api/restore", body.into()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(other.library().await.anime.is_empty());
}

#[tokio::test]
async fn manga_are_looked_up_on_anilist_with_their_authors() {
    let app = TestApp::with_credentials(Credentials::default()).await;
    let berserk = json!({
        "id": 30002, "idMal": 2, "format": "MANGA", "chapters": null, "volumes": null,
        "countryOfOrigin": "JP", "genres": ["Action"], "isAdult": false, "bannerImage": null,
        "title": { "romaji": "Berserk", "english": "Berserk", "native": "ベルセルク" },
        "startDate": { "year": 1989, "month": 8, "day": 25 },
        "staff": { "edges": [
            { "role": "Story & Art (vols 1-41)", "node": { "name": { "full": "Kentarou Miura" } } },
            { "role": "Story & Art (vols 41- )", "node": { "name": { "full": "Studio Gaga" } } },
            { "role": "Translator (Portuguese)", "node": { "name": { "full": "Someone" } } }
        ] },
        "description": "Guts, a former mercenary...",
        "coverImage": { "extraLarge": "https://s4.anilist.co/b.jpg", "large": null }
    });
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .and(body_string_contains("type: MANGA"))
        .and(body_partial_json(
            json!({ "variables": { "search": "berserk" } }),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": { "Page": { "media": [berserk.clone()] } }
        })))
        .mount(&app.providers)
        .await;
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .and(body_partial_json(json!({ "variables": { "id": 30002 } })))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "data": { "Media": berserk } })),
        )
        .mount(&app.providers)
        .await;

    let found: Vec<MangaResult> = app
        .ok(Method::GET, "/api/manga/search?q=berserk", Value::Null)
        .await;
    let first = &found[0];
    assert_eq!(
        (first.anilist_id, first.title.as_str()),
        (Some(30002), "Berserk")
    );
    // The same as the title, so not repeated.
    assert_eq!(first.title_romaji, None);
    assert_eq!(first.format, Some(MangaFormat::Manga));
    assert_eq!(first.country.as_deref(), Some("JP"));
    assert_eq!((first.chapters, first.volumes), (None, None));
    assert_eq!(first.published_on, "1989-08-25".parse().ok());
    assert_eq!(
        first.authors.as_deref(),
        Some("Kentarou Miura, Studio Gaga")
    );
    let one: MangaResult = app
        .ok(Method::GET, "/api/manga/anilist/30002", Value::Null)
        .await;
    assert_eq!(&one, first);
}

/// As domain rule 1 for games: reading a manga to its end is recorded only by the user.
#[tokio::test]
async fn manga_are_added_by_hand_and_read_ones_are_recorded_explicitly() {
    let app = TestApp::new().await;
    let manga: Manga = app
        .ok(
            Method::POST,
            "/api/manga",
            json!({ "title": "Vagabond", "status": "reading", "chapters": 327, "volumes": 37,
                    "anilist_id": 30656, "country": "JP" }),
        )
        .await;
    assert_eq!(manga.data.status, Some(MangaStatus::Reading));
    let uri = format!("/api/manga/{}", manga.id);
    let mut input = manga.data.clone();
    input.progress = 120;
    let counted: Manga = app.ok(Method::PUT, &uri, json!(input)).await;
    assert_eq!(counted.data.progress, 120);

    let mut too_far = input.clone();
    too_far.progress = 400;
    for (verb, uri, body) in [
        (Method::PUT, uri.as_str(), json!(too_far)),
        (
            Method::POST,
            "/api/manga",
            json!({ "title": "x", "volumes": 0 }),
        ),
        (Method::POST, "/api/manga", json!(input)),
        (
            Method::POST,
            "/api/read",
            json!({ "manga_id": manga.id, "rating": 11 }),
        ),
    ] {
        let (status, _) = app.send(verb, uri, Body::from(body.to_string())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }

    let read: ReadEntry = app
        .ok(
            Method::POST,
            "/api/read",
            json!({ "manga_id": manga.id, "finished_on": "2026-12-01", "rating": 10 }),
        )
        .await;
    let library = app.library().await;
    assert_eq!(library.read, std::slice::from_ref(&read));
    let after = &library.manga[0].data;
    assert_eq!((after.status, after.progress), (None, 0));
    // Nothing of the anime or the games moved.
    assert!(library.anime.is_empty() && library.finished.is_empty());

    let backup: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    assert_eq!((backup.manga.len(), backup.read.len()), (1, 1));
    let other = TestApp::new().await;
    let body = serde_json::to_string(&backup).unwrap();
    let (status, _) = other.send(Method::POST, "/api/restore", body.into()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let mut restored: Backup = other.ok(Method::GET, "/api/backup", Value::Null).await;
    restored.created_at = backup.created_at;
    assert_eq!(restored, backup);

    let (status, _) = app.send(Method::DELETE, &uri, Body::empty()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let library = app.library().await;
    assert!(library.manga.is_empty() && library.read.is_empty());
}

/// An anime as MyAnimeList's API describes it.
fn mal_node(id: i64, title: &str, english: &str) -> Value {
    json!({ "node": {
        "id": id, "title": title,
        "main_picture": { "medium": "https://cdn.myanimelist.net/m.jpg",
                          "large": "https://cdn.myanimelist.net/l.jpg" },
        "alternative_titles": { "synonyms": [], "en": english, "ja": "葬送のフリーレン" },
        "start_date": "2023-09-29", "synopsis": "An elf mage.\n\n[Written by MAL Rewrite]",
        "genres": [{ "id": 2, "name": "Adventure" }], "media_type": "tv", "num_episodes": 28,
        "start_season": { "year": 2023, "season": "fall" },
        "studios": [{ "id": 11, "name": "Madhouse" }], "nsfw": "white"
    }})
}

#[tokio::test]
async fn myanimelist_is_a_second_source_and_answers_when_anilist_fails() {
    let app = TestApp::new().await;
    Mock::given(method("GET"))
        .and(path("/mal/anime"))
        .and(has_header("X-MAL-Client-ID", "mal-client"))
        .and(query_param("q", "frieren"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [mal_node(52991, "Sousou no Frieren", "Frieren: Beyond Journey's End")]
        })))
        .mount(&app.providers)
        .await;
    Mock::given(method("GET"))
        .and(path("/mal/manga"))
        .and(query_param("q", "berserk"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "node": {
            "id": 2, "title": "Berserk", "media_type": "manga", "num_chapters": 0,
            "num_volumes": 0, "nsfw": "gray", "start_date": "1989-08",
            "alternative_titles": { "en": "Berserk", "ja": "ベルセルク" },
            "authors": [
                { "node": { "first_name": "Kentarou", "last_name": "Miura" }, "role": "Story & Art" }
            ]
        }}]})))
        .mount(&app.providers)
        .await;
    Mock::given(method("GET"))
        .and(path("/mal/anime/52991"))
        .and(query_param_contains("fields", "num_list_users"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 52991, "mean": 9.3, "rank": 1, "popularity": 150, "num_list_users": 1_200_000
        })))
        .mount(&app.providers)
        .await;
    // AniList is down.
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&app.providers)
        .await;

    let asked: Vec<AnimeResult> = app
        .ok(
            Method::GET,
            "/api/anime/search?q=frieren&source=mal",
            Value::Null,
        )
        .await;
    let fallback: Vec<AnimeResult> = app
        .ok(Method::GET, "/api/anime/search?q=frieren", Value::Null)
        .await;
    assert_eq!(asked, fallback);
    let frieren = &asked[0];
    assert_eq!(frieren.source, MediaSource::Mal);
    assert_eq!((frieren.anilist_id, frieren.mal_id), (None, Some(52991)));
    assert_eq!(frieren.title, "Frieren: Beyond Journey's End");
    assert_eq!(frieren.title_romaji.as_deref(), Some("Sousou no Frieren"));
    assert_eq!(
        (frieren.season, frieren.season_year),
        (Some(AnimeSeason::Fall), Some(2023))
    );
    assert_eq!(frieren.episodes, Some(28));
    assert_eq!(frieren.summary.as_deref(), Some("An elf mage."));
    assert_eq!(
        frieren.cover_url.as_deref(),
        Some("https://cdn.myanimelist.net/l.jpg")
    );
    // Too short for MyAnimeList, which would refuse it.
    let short: Vec<AnimeResult> = app
        .ok(
            Method::GET,
            "/api/anime/search?q=ab&source=mal",
            Value::Null,
        )
        .await;
    assert!(short.is_empty());

    let manga: Vec<MangaResult> = app
        .ok(
            Method::GET,
            "/api/manga/search?q=berserk&source=mal",
            Value::Null,
        )
        .await;
    assert_eq!(manga[0].authors.as_deref(), Some("Kentarou Miura"));
    assert_eq!((manga[0].chapters, manga[0].volumes), (None, None));
    assert_eq!(manga[0].published_on, "1989-08-01".parse().ok());

    let stats: MalStats = app
        .ok(Method::GET, "/api/anime/mal/52991/stats", Value::Null)
        .await;
    assert_eq!(
        (stats.mean, stats.rank, stats.members),
        (Some(9.3), Some(1), Some(1_200_000))
    );

    // Added from MyAnimeList, the same anime is refused when it comes again.
    let input = frieren.input();
    let _: Anime = app.ok(Method::POST, "/api/anime", json!(input)).await;
    let (status, _) = app
        .send(
            Method::POST,
            "/api/anime",
            Body::from(json!(input).to_string()),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn myanimelist_without_a_client_id_says_so_and_anilist_errors_stay() {
    let app = TestApp::with_credentials(Credentials::default()).await;
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&app.providers)
        .await;
    let (status, _) = app
        .send(
            Method::GET,
            "/api/anime/search?q=frieren&source=mal",
            Body::empty(),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    // With nobody to answer instead, the failure of AniList is what the user sees.
    let (status, _) = app
        .send(Method::GET, "/api/anime/search?q=frieren", Body::empty())
        .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    let status: IntegrationStatus = app.ok(Method::GET, "/api/integrations", Value::Null).await;
    assert!(!status.mal);
}

#[tokio::test]
async fn an_id_of_myanimelist_is_kept_once_but_never_locks_what_has_it() {
    let app = TestApp::new().await;
    let first: Anime = app
        .ok(
            Method::POST,
            "/api/anime",
            json!({ "title": "Frieren", "mal_id": 52991, "episodes": 28 }),
        )
        .await;
    let second: Anime = app
        .ok(Method::POST, "/api/anime", json!({ "title": "Só o nome" }))
        .await;
    // Linking another to the same anime of MyAnimeList is refused.
    let (status, _) = app
        .send(
            Method::PUT,
            &format!("/api/anime/{}", second.id),
            Body::from(json!({ "title": "Só o nome", "mal_id": 52991 }).to_string()),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // The one that has it changes as it likes.
    let mut counted = first.data.clone();
    counted.progress = 3;
    let counted: Anime = app
        .ok(
            Method::PUT,
            &format!("/api/anime/{}", first.id),
            json!(counted),
        )
        .await;
    assert_eq!(counted.data.progress, 3);

    // A backup with the same id of MyAnimeList twice would lock both: it is refused.
    let mut backup: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    backup.anime[1].data.mal_id = Some(52991);
    let body = serde_json::to_string(&backup).unwrap();
    let (status, _) = app.send(Method::POST, "/api/restore", body.into()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn when_myanimelist_cannot_answer_for_anilist_its_failure_is_what_shows() {
    let app = TestApp::new().await;
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&app.providers)
        .await;
    Mock::given(method("GET"))
        .and(path("/mal/anime"))
        .respond_with(ResponseTemplate::new(429))
        .mount(&app.providers)
        .await;
    // MyAnimeList fails too: the error of AniList, asked first, stays.
    let (status, body) = app
        .send(Method::GET, "/api/anime/search?q=frieren", Body::empty())
        .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(String::from_utf8_lossy(&body).contains("AniList"));
    // Too short for MyAnimeList: no empty list hides the failure.
    let (status, _) = app
        .send(Method::GET, "/api/anime/search?q=86", Body::empty())
        .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn a_light_novel_whose_chapters_nobody_counts_is_counted_by_volume() {
    let app = TestApp::new().await;
    let novel: Manga = app
        .ok(
            Method::POST,
            "/api/manga",
            json!({ "title": "Mushoku Tensei", "format": "novel", "volumes": 26, "progress": 26 }),
        )
        .await;
    let uri = format!("/api/manga/{}", novel.id);
    let mut too_far = novel.data.clone();
    too_far.progress = 27;
    let (status, _) = app
        .send(Method::PUT, &uri, Body::from(json!(too_far).to_string()))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}
