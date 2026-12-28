//! The games of the catalogue and their playthroughs, merges, collections, the queue and the gallery.

use super::*;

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
    assert_eq!(library.gallery[0].owner.game(), Some(keep.id));

    let (status, _) = app
        .send(Method::POST, &uri, json!({ "from": [] }).to_string().into())
        .await;
    assert!(status.is_client_error());
}

/// Looking for metadata takes seconds, in which the user goes on editing the game.
#[tokio::test]
async fn a_match_keeps_what_was_edited_while_it_was_looked_for() {
    let app = TestApp::new().await;
    let game: Game = app
        .ok(Method::POST, "/api/games", json!({ "title": "Celeste" }))
        .await;
    let found: uroboros_shared::SearchResult = serde_json::from_value(json!({
        "provider": "igdb", "external_id": "26226", "title": "Celeste",
        "cover_url": "https://cdn/celeste.png", "cover_explicit": false,
        "genres": ["Platform"], "platforms": []
    }))
    .unwrap();
    let uri = format!("/api/games/{}", game.id);
    let _: Game = app
        .ok(
            Method::PUT,
            &uri,
            json!({ "title": "Celeste", "notes": "Capítulo 7", "status": "playing" }),
        )
        .await;
    let db = &app.state.db;
    let matched = db
        .apply_match(game.id, "Celeste", std::slice::from_ref(&found))
        .await
        .unwrap();
    let matched = matched.unwrap().data;
    assert_eq!(matched.notes, "Capítulo 7");
    assert!(matched.status.is_some());
    assert_eq!(matched.igdb_id, Some(26226));

    // Under another title it may be another game, which nobody looked for.
    let _: Game = app
        .ok(Method::PUT, &uri, json!({ "title": "Towerfall" }))
        .await;
    let matched = db
        .apply_match(game.id, "Celeste", std::slice::from_ref(&found))
        .await
        .unwrap();
    assert!(matched.is_none());
    assert_eq!(app.library().await.games[0].data.igdb_id, None);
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
            .filter(|image| image.owner == GalleryOwner::Game(echoes))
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
    let of_first: Vec<&GalleryImage> = gallery
        .iter()
        .filter(|i| i.owner.game() == Some(first))
        .collect();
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
    assert_eq!(gallery[0].owner.game(), Some(second));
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

/// Steam is a source as any other: the id of the store, the game's own or that of the account game
/// linked to it, says which game it is without looking for its title.
#[tokio::test]
async fn a_match_fills_what_is_missing_from_the_steam_app_it_knows() {
    let app = TestApp::new().await;
    app.mock_steam(json!([{ "appid": 10, "name": "Control" }]), json!({}))
        .await;
    app.mock(
        "GET",
        "/steam_api/IStoreBrowseService/GetItems/v1",
        json!({ "response": { "store_items": [{
            "appid": 10, "name": "Control Ultimate Edition",
            "basic_info": { "short_description": "A federal bureau.",
                            "developers": [{ "name": "Remedy" }] },
            "assets": { "asset_url_format": "steam/apps/10/${FILENAME}?t=1",
                        "library_capsule": "library_600x900.jpg" },
            // Action is not a genre of IGDB, and two tags are the same one.
            "tags": [{ "tagid": 19 }, { "tagid": 21 }, { "tagid": 3814 }, { "tagid": 1774 }],
            "release": { "steam_release_date": 1598486400 }
        }]}}),
    )
    .await;
    let own: Game = app
        .ok(
            Method::POST,
            "/api/games",
            json!({ "title": "Controle", "steam_app_id": 10,
                    "cover_url": "https://mine/cover.png", "developer": "Eu" }),
        )
        .await;
    let by_hand: Game = app
        .ok(Method::POST, "/api/games", json!({ "title": "O da conta" }))
        .await;
    let sync = "/api/platform-games/sync/steam";
    let _: Value = app.ok(Method::POST, sync, Value::Null).await;
    let _: Value = app
        .ok(
            Method::PUT,
            "/api/platform-games/link",
            json!({ "platform": "steam", "external_id": "10", "game_id": by_hand.id }),
        )
        .await;

    let look_up = async |id: i64| -> Option<Game> {
        let uri = format!("/api/games/{id}/match");
        let report: MatchReport = app.ok(Method::POST, &uri, Value::Null).await;
        report.game
    };
    let filled = look_up(own.id).await.unwrap().data;
    assert_eq!(filled.title, "Controle");
    assert_eq!(filled.summary.as_deref(), Some("A federal bureau."));
    assert_eq!(filled.genres, ["Adventure", "Shooter"]);
    assert_eq!(filled.release_date.unwrap().to_string(), "2020-08-27");
    // What the user chose stays.
    assert_eq!(filled.cover_url.as_deref(), Some("https://mine/cover.png"));
    assert_eq!(filled.developer.as_deref(), Some("Eu"));

    let filled = look_up(by_hand.id).await.unwrap().data;
    assert_eq!(filled.steam_app_id, Some(10));
    assert_eq!(filled.developer.as_deref(), Some("Remedy"));
    assert!(filled.cover_url.is_some());
    // There is nothing else to fill in, so nothing is said to have been found.
    assert!(look_up(by_hand.id).await.is_none());
}

/// IGDB knows which of its games a Steam app is, and says more of it than the store.
#[tokio::test]
async fn a_match_reaches_igdb_through_the_steam_app() {
    let app = TestApp::new().await;
    app.mock(
        "POST",
        "/twitch/token",
        json!({ "access_token": "t", "expires_in": 3600 }),
    )
    .await;
    app.mock(
        "POST",
        "/igdb/external_games",
        json!([{ "game": 7, "uid": "10" }]),
    )
    .await;
    app.mock(
        "POST",
        "/igdb/games",
        json!([{ "id": 7, "name": "Another Title", "summary": "About",
                 "genres": [{ "name": "Shooter" }] }]),
    )
    .await;
    let game: Game = app
        .ok(
            Method::POST,
            "/api/games",
            json!({ "title": "Controle", "steam_app_id": 10 }),
        )
        .await;
    let uri = format!("/api/games/{}/match", game.id);
    let report: MatchReport = app.ok(Method::POST, &uri, Value::Null).await;
    let filled = report.game.unwrap().data;
    assert_eq!(filled.igdb_id, Some(7));
    assert_eq!(filled.steam_app_id, Some(10));
    assert_eq!(filled.genres, ["Shooter"]);
}
