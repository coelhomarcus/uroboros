//! The boxes of the games: VNDB, LaunchBox and GameTDB.

use super::*;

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

/// Written with other numerals than those of LaunchBox, a game still has its box, but only when none
/// has the title as the user wrote it.
#[tokio::test]
async fn finds_the_box_of_a_title_written_in_another_way() {
    let app = TestApp::new().await;
    let file = metadata(&[
        (1, "Final Fantasy VII", "Sony Playstation", 1997),
        (2, "Street Fighter V", "Sony Playstation 4", 2016),
        (3, "Street Fighter 5", "Sony Playstation 4", 2016),
    ]);
    Mock::given(path("/launchbox/Metadata.zip"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(file))
        .mount(&app.providers)
        .await;
    sync::boxes(&app.state).await.unwrap();
    let mut ids = Vec::new();
    for (title, platform) in [("Final Fantasy 7", "PS1"), ("Street Fighter 5", "PS4")] {
        let game: Game = app
            .ok(
                Method::POST,
                "/api/games",
                json!({ "title": title, "platform": platform }),
            )
            .await;
        ids.push(game.id);
    }
    let previews: HashMap<i64, BoxArt> =
        app.ok(Method::GET, "/api/box-previews", Value::Null).await;
    for (id, front) in ids.into_iter().zip(["1-Front.jpg", "3-Front.jpg"]) {
        let boxes: Vec<BoxArt> = app
            .ok(Method::GET, &format!("/api/games/{id}/boxes"), Value::Null)
            .await;
        let fronts: Vec<_> = boxes.iter().map(|art| art.front.url.as_str()).collect();
        assert_eq!(
            fronts,
            [format!("https://images.launchbox-app.com/{front}")]
        );
        assert_eq!(previews.get(&id), boxes.first());
    }
}
