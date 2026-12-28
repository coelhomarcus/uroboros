//! Comics: Comic Vine, and what was read.

use chrono::{Days, Utc};

use super::*;

/// What every answer of Comic Vine comes in.
fn answer(results: Value) -> Value {
    json!({ "status_code": 1, "error": "OK", "limit": 100, "offset": 0, "results": results })
}

fn volume(id: i64, name: &str, year: &str) -> Value {
    json!({
        "id": id, "name": name, "start_year": year, "count_of_issues": 15,
        "publisher": { "id": 10, "name": "DC Comics" },
        "deck": "Short.", "description": "<p>Without the <i>mansion</i>.</p><h4>Editions</h4>",
        "image": { "super_url": format!("https://comicvine.gamespot.com/a/uploads/{id}.jpg") },
        "first_issue": { "id": 1 }, "last_issue": { "id": 2 }
    })
}

impl TestApp {
    async fn mock_comicvine(&self, at: &str, reply: Value) {
        Mock::given(method("GET"))
            .and(path(format!("/comicvine/{at}/")))
            .and(query_param("api_key", "comicvine-key"))
            .and(query_param("format", "json"))
            .respond_with(ResponseTemplate::new(200).set_body_json(reply))
            .mount(&self.providers)
            .await;
    }
}

#[tokio::test]
async fn comics_are_looked_up_on_comic_vine() {
    let app = TestApp::new().await;
    let mut nameless = volume(9, "Batman", "20??");
    nameless["image"] = json!({ "super_url": "https://comicvine.gamespot.com/a/1-blank.png" });
    nameless["description"] = Value::Null;
    app.mock_comicvine(
        "search",
        answer(json!([nameless, volume(7, "Absolute Batman", "2024")])),
    )
    .await;

    let found: Vec<ComicResult> = app
        .ok(
            Method::GET,
            "/api/comics/search?q=%20absolute%20batman%20",
            Value::Null,
        )
        .await;
    // Comic Vine put the other first, which says only half of what was searched for.
    let first = &found[0];
    assert_eq!(
        (first.comicvine_id, first.title.as_str(), first.start_year),
        (7, "Absolute Batman", Some(2024))
    );
    assert_eq!(first.publisher.as_deref(), Some("DC Comics"));
    assert_eq!(first.issues, Some(15));
    assert_eq!(first.summary.as_deref(), Some("Without the mansion."));
    assert!(first.cover_url.is_some());
    // The picture it shows for what has none is no cover.
    assert_eq!(
        (found[1].cover_url.as_ref(), found[1].start_year),
        (None, None)
    );
    assert_eq!(found[1].summary.as_deref(), Some("Short."));

    let searches = (app.providers.received_requests().await.unwrap().iter())
        .filter(|request| {
            request
                .url
                .query()
                .unwrap_or_default()
                .contains("resources=volume")
        })
        .count();
    assert_eq!(searches, 1);
}

/// Its issues say who made it, when it came out and whether more are coming.
#[tokio::test]
async fn a_comic_is_completed_by_its_first_and_last_issues() {
    let app = TestApp::new().await;
    app.mock_comicvine(
        "volume/4050-7",
        answer(volume(7, "Absolute Batman", "2024")),
    )
    .await;
    app.mock_comicvine(
        "issue/4000-1",
        answer(json!({
            "cover_date": "2024-12-01", "store_date": "2024-10-09",
            "person_credits": [
                { "name": "Nick Dragotta", "role": "penciler, inker, cover" },
                { "name": "Scott Snyder", "role": "writer" }
            ]
        })),
    )
    .await;
    let recent = Utc::now().date_naive() - Days::new(20);
    app.mock_comicvine("issue/4000-2", answer(json!({ "cover_date": recent })))
        .await;

    let comic: ComicResult = app
        .ok(Method::GET, "/api/comics/comicvine/7", Value::Null)
        .await;
    assert_eq!(
        comic.authors.as_deref(),
        Some("Scott Snyder, Nick Dragotta")
    );
    assert_eq!(comic.published_on, "2024-10-09".parse().ok());
    assert!(comic.is_ongoing);
    assert_eq!(comic.input().total(), None);

    // One whose issues cannot be read is still described.
    let mut old = volume(8, "Watchmen", "1986");
    old["first_issue"] = json!({ "id": 80 });
    old["last_issue"] = json!({ "id": 80 });
    app.mock_comicvine("volume/4050-8", answer(old)).await;
    let comic: ComicResult = app
        .ok(Method::GET, "/api/comics/comicvine/8", Value::Null)
        .await;
    assert_eq!((comic.authors, comic.is_ongoing), (None, false));

    app.mock_comicvine(
        "volume/4050-404",
        json!({ "status_code": 101, "error": "Object Not Found", "results": [] }),
    )
    .await;
    let (status, _) = app
        .send(Method::GET, "/api/comics/comicvine/404", Body::empty())
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_comic_offers_the_covers_of_its_issues() {
    let app = TestApp::new().await;
    app.mock_comicvine(
        "volume/4050-7",
        answer(volume(7, "Absolute Batman", "2024")),
    )
    .await;
    let issue = |url: &str| json!({ "image": { "super_url": url } });
    Mock::given(method("GET"))
        .and(path("/comicvine/issues/"))
        .and(query_param("filter", "volume:7"))
        .respond_with(ResponseTemplate::new(200).set_body_json(answer(json!([
            issue("https://comicvine.gamespot.com/a/uploads/7.jpg"),
            issue("https://comicvine.gamespot.com/a/uploads/issue-2.jpg"),
            { "image": null }
        ]))))
        .mount(&app.providers)
        .await;
    let art: MediaArt = app
        .ok(
            Method::GET,
            "/api/media/art?kind=comic&comicvine_id=7",
            Value::Null,
        )
        .await;
    let urls: Vec<&str> = art.covers.iter().map(|cover| cover.url.as_str()).collect();
    assert_eq!(
        urls,
        [
            "https://comicvine.gamespot.com/a/uploads/7.jpg",
            "https://comicvine.gamespot.com/a/uploads/issue-2.jpg"
        ]
    );
    assert!((art.covers.iter()).all(|cover| cover.source == MediaArtSource::ComicVine));
    assert!(art.banners.is_empty());
}

#[tokio::test]
async fn comic_vine_without_a_key_or_with_a_wrong_one_says_so() {
    let app = TestApp::with_credentials(Credentials::default()).await;
    let search = "/api/comics/search?q=batman";
    let (status, _) = app.send(Method::GET, search, Body::empty()).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let app = TestApp::new().await;
    Mock::given(method("GET"))
        .and(path("/comicvine/search/"))
        .respond_with(ResponseTemplate::new(401).set_body_json(
            json!({ "status_code": 100, "error": "Invalid API Key", "results": [] }),
        ))
        .mount(&app.providers)
        .await;
    let (status, body) = app.send(Method::GET, search, Body::empty()).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    let said = String::from_utf8_lossy(&body);
    assert!(said.contains("credentials") && !said.contains("comicvine-key"));
}

/// As domain rule 1 for games: reading a comic to its end is recorded only by the user.
#[tokio::test]
async fn comics_are_added_by_hand_and_read_ones_are_recorded_explicitly() {
    let app = TestApp::new().await;
    let comic: Comic = app
        .ok(
            Method::POST,
            "/api/comics",
            json!({ "title": "Watchmen", "status": "reading", "issues": 12, "start_year": 1986,
                    "publisher": " DC Comics ", "comicvine_id": 3622 }),
        )
        .await;
    assert_eq!(comic.data.status, Some(ComicStatus::Reading));
    assert_eq!(comic.data.publisher.as_deref(), Some("DC Comics"));
    let uri = format!("/api/comics/{}", comic.id);
    let mut input = comic.data.clone();
    input.progress = 5;
    let counted: Comic = app.ok(Method::PUT, &uri, json!(input)).await;
    assert_eq!(counted.data.progress, 5);

    let mut too_far = input.clone();
    too_far.progress = 13;
    for (verb, uri, body) in [
        (Method::PUT, uri.as_str(), json!(too_far)),
        (
            Method::POST,
            "/api/comics",
            json!({ "title": "x", "issues": 0 }),
        ),
        // There already.
        (Method::POST, "/api/comics", json!(input)),
        (
            Method::POST,
            "/api/comic-reads",
            json!({ "comic_id": comic.id, "rating": 11 }),
        ),
    ] {
        let (status, _) = app.send(verb, uri, Body::from(body.to_string())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    // One that goes on may have an issue Comic Vine does not count yet.
    too_far.is_ongoing = true;
    let _: Comic = app.ok(Method::PUT, &uri, json!(too_far)).await;

    let mut read: ComicReadEntry = app
        .ok(
            Method::POST,
            "/api/comic-reads",
            json!({ "comic_id": comic.id, "finished_on": "2026-12-01", "rating": 9 }),
        )
        .await;
    read.data.rating = Some(10);
    let read_uri = format!("/api/comic-reads/{}", read.id);
    let read: ComicReadEntry = app.ok(Method::PUT, &read_uri, json!(read.data)).await;
    let library = app.library().await;
    assert_eq!(library.comic_reads, std::slice::from_ref(&read));
    let after = &library.comics[0].data;
    assert_eq!((after.status, after.progress), (None, 0));
    // Nothing of the manga or the games moved.
    assert!(library.read.is_empty() && library.finished.is_empty());

    let backup: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    assert_eq!((backup.comics.len(), backup.comic_reads.len()), (1, 1));
    let other = TestApp::new().await;
    let body = serde_json::to_string(&backup).unwrap();
    let (status, _) = other.send(Method::POST, "/api/restore", body.into()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let mut restored: Backup = other.ok(Method::GET, "/api/backup", Value::Null).await;
    restored.created_at = backup.created_at;
    assert_eq!(restored, backup);

    let (status, _) = app.send(Method::DELETE, &read_uri, Body::empty()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(app.library().await.comic_reads.is_empty());
}

#[tokio::test]
async fn a_removed_comic_comes_back_with_its_reads_and_images() {
    let app = TestApp::new().await;
    let comic: Comic = app
        .ok(
            Method::POST,
            "/api/comics",
            json!({ "title": "Saga", "comicvine_id": 46568 }),
        )
        .await;
    let _: ComicReadEntry = app
        .ok(
            Method::POST,
            "/api/comic-reads",
            json!({ "comic_id": comic.id, "notes": "Bom" }),
        )
        .await;
    let _: GalleryImage = app
        .ok(
            Method::POST,
            &format!("/api/{}", GalleryOwner::Comic(comic.id).route()),
            json!({ "hash": "a".repeat(64), "format": "png" }),
        )
        .await;
    let before: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    let removed = RemovedComic {
        comic: before.comics[0].clone(),
        read: before.comic_reads.clone(),
        gallery: before.gallery.clone(),
    };
    let uri = format!("/api/comics/{}", comic.id);
    let (status, _) = app.send(Method::DELETE, &uri, Body::empty()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let gone = app.library().await;
    assert!(gone.comics.is_empty() && gone.comic_reads.is_empty() && gone.gallery.is_empty());

    let restore = "/api/comics/restore";
    let body = json!(removed).to_string();
    let (status, _) = app.send(Method::POST, restore, body.clone().into()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let mut after: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    after.created_at = before.created_at;
    assert_eq!(after, before);
    // There already, it is not put beside itself.
    let (status, _) = app.send(Method::POST, restore, body.into()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}
