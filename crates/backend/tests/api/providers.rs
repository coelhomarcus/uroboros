//! What the providers describe: art, times to beat, store pages, translations, news, and whether they work.

use super::*;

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
async fn account_profiles_come_from_every_account() {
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
    app.mock(
        "GET",
        "/vndb/user",
        json!({ "reader": { "id": "u2", "username": "Reader" } }),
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
            AccountProfile {
                platform: Platform::Vndb,
                name: "Reader".into(),
                avatar_url: None,
            },
        ]
    );
    // Kept for a while: Steam is asked once.
    let _: Vec<AccountProfile> = app
        .ok(Method::GET, "/api/accounts/profiles", Value::Null)
        .await;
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

/// A provider asked too much says how long to wait: what it refused is asked again after that, and
/// neither the user nor the health of the service hears of it.
#[tokio::test]
async fn waits_and_asks_again_when_a_provider_is_asked_too_much() {
    let app = TestApp::new().await;
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
        .up_to_n_times(2)
        .expect(2)
        .mount(&app.providers)
        .await;
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": { "Media": { "id": 1, "title": { "romaji": "Cowboy Bebop" } } }
        })))
        .expect(1)
        .mount(&app.providers)
        .await;
    let found: AnimeResult = app
        .ok(Method::GET, "/api/anime/anilist/1", Value::Null)
        .await;
    assert_eq!(found.title, "Cowboy Bebop");
    let health: Vec<ServiceHealth> = app
        .ok(Method::GET, "/api/integrations/health", Value::Null)
        .await;
    assert!((health.iter()).all(|health| !health.is_failing()));
}

/// One that asks for longer than anybody would wait has its refusal shown at once.
#[tokio::test]
async fn does_not_wait_longer_than_the_user_would() {
    let app = TestApp::new().await;
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "600"))
        .expect(1)
        .mount(&app.providers)
        .await;
    let (status, body) = app
        .send(Method::GET, "/api/anime/anilist/1", Body::empty())
        .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(String::from_utf8_lossy(&body).contains("rate limited"));
}
