//! End-to-end tests of the API, against mocked providers and a SQLite database in memory: the
//! harness here, the tests in a file per part of the app.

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
    AnimeOutlook, AnimeResult, AnimeSeason, AnimeStatus, Artwork, ArtworkGame, Backup, BoxArt,
    Collection, Comic, ComicReadEntry, ComicResult, ComicStatus, CoversSwitched, DatePrecision,
    Film, FilmResult, FilmStatus, FilmWatchEntry, FinishedEntry, FoundOffer, FriendOwner,
    FriendsProblem, GalleryImage, GalleryOwner, Game, GameLink, GameStatus, IntegrationStatus,
    Library, LogoPlace, LogoPosition, MalStats, Manga, MangaFormat, MangaResult, MangaStatus,
    MatchReport, MediaArt, MediaArtSource, MediaKind, MediaPicture, MediaSource, MediaStage,
    NewsItem, NewsKind, PageArt, Platform, PlatformGame, PlayStationOffer, PlusTier, Presence,
    PricePoint, ReadEntry, RelatedWork, Relation, RemovedAnime, RemovedComic, RemovedFilm,
    RemovedGame, RemovedManga, RemovedSeries, SearchResult, Series, SeriesResult, SeriesStatus,
    SeriesWatchEntry, Service, ServiceHealth, Showcase, StorePrice, SyncReport, TimeSource,
    TimeToBeat, Translation, TrophyGrade, WatchEntry, WorkFormat,
};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{
        body_partial_json, body_string_contains, header as has_header, method, path, query_param,
        query_param_contains,
    },
};

use zip::{ZipWriter, write::SimpleFileOptions};

mod accounts;
mod backup;
mod boxes;
mod catalogue;
mod comics;
mod films_and_series;
mod friends;
mod media;
mod providers;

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
            comicvine_key: Some("comicvine-key".into()),
            tmdb_key: Some("tmdb-key".into()),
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
