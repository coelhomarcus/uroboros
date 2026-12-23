//! Syncs of the accounts, their wishlists, prices, achievements and what the user links and hides.

use super::*;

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
    let mut told = app.backend.synced();
    sync::all(&app.state).await;
    // The app shows what it wrote without being asked to read again.
    assert!(told.has_changed().unwrap());
    told.mark_unchanged();
    let synced = app.library().await;
    assert_eq!(synced.platform_games.len(), 6);
    assert_eq!(synced.finished, before.finished);
    assert_eq!(synced.games, before.games);

    // Steam answers with an empty account and the others do not answer at all.
    app.providers.reset().await;
    app.mock_steam(json!([]), json!({})).await;
    sync::all(&app.state).await;
    assert_eq!(app.library().await.platform_games, synced.platform_games);
    assert!(!told.has_changed().unwrap());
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
    let told = app.backend.synced();
    sync::all(&app.state).await;
    assert!(expired().await);
    assert!(told.has_changed().unwrap());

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
