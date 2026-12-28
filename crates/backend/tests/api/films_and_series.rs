//! Films and series: TMDB, and what was watched.

use super::*;

impl TestApp {
    async fn mock_tmdb(&self, at: &str, reply: Value) {
        Mock::given(method("GET"))
            .and(path(format!("/tmdb/{at}")))
            .and(query_param("api_key", "tmdb-key"))
            .respond_with(ResponseTemplate::new(200).set_body_json(reply))
            .mount(&self.providers)
            .await;
    }
}

#[tokio::test]
async fn films_and_series_are_each_found_in_a_search_of_their_own() {
    let app = TestApp::new().await;
    app.mock_tmdb(
        "search/movie",
        json!({
            "page": 1, "total_pages": 1, "total_results": 2,
            "results": [
                { "id": 603, "title": "Matrix", "original_title": "The Matrix",
                  "release_date": "1999-03-31", "overview": "Um hacker.", "poster_path": "/m.jpg",
                  "backdrop_path": "/b.jpg", "adult": false, "genre_ids": [28] },
                { "id": 9, "title": "" }
            ]
        }),
    )
    .await;
    app.mock_tmdb(
        "search/tv",
        json!({
            "page": 1, "total_pages": 1, "total_results": 1,
            "results": [
                { "id": 603, "name": "Threat Matrix", "original_name": "Threat Matrix",
                  "first_air_date": "", "overview": "", "poster_path": null,
                  "backdrop_path": null, "origin_country": ["US"] }
            ]
        }),
    )
    .await;

    let films: Vec<FilmResult> = app
        .ok(Method::GET, "/api/films/search?q=%20matrix%20", Value::Null)
        .await;
    // Not the one without a name.
    assert_eq!(films.len(), 1);
    let film = &films[0];
    assert_eq!((film.tmdb_id, film.title.as_str()), (603, "Matrix"));
    assert_eq!(film.title_original.as_deref(), Some("The Matrix"));
    assert_eq!(film.released_on, "1999-03-31".parse().ok());
    assert_eq!(
        film.cover_url.as_deref(),
        Some("https://image.tmdb.org/t/p/w780/m.jpg")
    );
    assert!(film.banner_url.as_deref().unwrap().ends_with("/b.jpg"));

    let series: Vec<SeriesResult> = app
        .ok(Method::GET, "/api/series/search?q=matrix", Value::Null)
        .await;
    assert_eq!(series.len(), 1);
    assert_eq!(
        (series[0].tmdb_id, series[0].title.as_str()),
        (603, "Threat Matrix")
    );
    // Said once when it is the same, and nothing of what is empty.
    let series = &series[0];
    assert_eq!(
        (&series.title_original, &series.summary, series.released_on),
        (&None, &None, None)
    );
    let asked = app.providers.received_requests().await.unwrap();
    assert!((asked.iter()).all(|one| one.url.query().unwrap().contains("language=pt-BR")));
}

#[tokio::test]
async fn a_film_says_who_directed_it_and_a_series_what_aired_of_it() {
    let app = TestApp::new().await;
    app.mock_tmdb(
        "movie/603",
        json!({
            "id": 603, "title": "Matrix", "original_title": "The Matrix", "overview": "",
            "release_date": "1999-03-31", "runtime": 136, "status": "Released",
            "genres": [{ "id": 28, "name": "Ação" }],
            "production_companies": [{ "id": 1, "name": "Village Roadshow" }],
            "credits": { "cast": [], "crew": [
                { "name": "Don Davis", "job": "Original Music Composer" },
                { "name": "Lana Wachowski", "job": "Director" },
                { "name": "Lilly Wachowski", "job": "Director" }
            ] },
            "translations": { "translations": [
                { "iso_639_1": "pt", "data": { "overview": "" } },
                { "iso_639_1": "en", "data": { "overview": "A hacker." } }
            ] }
        }),
    )
    .await;
    let film: FilmResult = app
        .ok(Method::GET, "/api/films/tmdb/603", Value::Null)
        .await;
    assert_eq!(
        film.directors.as_deref(),
        Some("Lana Wachowski, Lilly Wachowski")
    );
    assert_eq!((film.minutes, film.genres.len()), (Some(136), 1));
    // Nobody wrote it in Portuguese.
    assert_eq!(film.summary.as_deref(), Some("A hacker."));

    let series = |status: &str| {
        json!({
            "id": 1396, "name": "Severance", "original_name": "Severance",
            "first_air_date": "2022-02-17", "overview": "Mark.", "status": status,
            "episode_run_time": [], "number_of_episodes": 20, "number_of_seasons": 3,
            "created_by": [{ "id": 1, "name": "Dan Erickson" }],
            "networks": [{ "id": 1, "name": "Apple TV+" }],
            "genres": [], "production_companies": [{ "id": 2, "name": "Red Hour" }],
            "seasons": [
                { "season_number": 0, "episode_count": 5 },
                { "season_number": 1, "episode_count": 9 },
                { "season_number": 2, "episode_count": 10 },
                { "season_number": 3, "episode_count": 1 }
            ],
            "last_episode_to_air": { "season_number": 2, "episode_number": 4, "runtime": 50 }
        })
    };
    app.mock_tmdb("tv/1", series("Returning Series")).await;
    app.mock_tmdb("tv/2", series("Ended")).await;
    let going: SeriesResult = app.ok(Method::GET, "/api/series/tmdb/1", Value::Null).await;
    assert_eq!((going.episodes, going.is_ongoing), (Some(13), true));
    assert_eq!(going.seasons, [9, 10, 1]);
    assert_eq!(going.minutes, Some(50));
    assert_eq!(going.network.as_deref(), Some("Apple TV+"));
    assert_eq!(going.creators.as_deref(), Some("Dan Erickson"));
    assert_eq!(going.input().total(), None);
    let over: SeriesResult = app.ok(Method::GET, "/api/series/tmdb/2", Value::Null).await;
    assert_eq!(over.input().total(), Some(20));

    for uri in ["/api/films/tmdb/404", "/api/series/tmdb/404"] {
        let (status, _) = app.send(Method::GET, uri, Body::empty()).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn one_offers_its_posters_and_banners() {
    let app = TestApp::new().await;
    app.mock_tmdb(
        "tv/1396/images",
        json!({
            "id": 1396,
            "posters": [{ "file_path": "/pt.jpg" }, { "file_path": "/en.jpg" }],
            "backdrops": [{ "file_path": "/wide.jpg" }], "logos": []
        }),
    )
    .await;
    let uri = "/api/media/art?kind=series&tmdb_id=1396";
    let art: MediaArt = app.ok(Method::GET, uri, Value::Null).await;
    assert_eq!(art.covers.len(), 2);
    assert_eq!(
        art.banners[0].url,
        "https://image.tmdb.org/t/p/w1280/wide.jpg"
    );
    assert!((art.covers.iter()).all(|cover| cover.source == MediaArtSource::Tmdb));

    // The film of the same number is another.
    app.mock_tmdb(
        "movie/1396/images",
        json!({ "id": 1396, "posters": [{ "file_path": "/film.jpg" }] }),
    )
    .await;
    let uri = "/api/media/art?kind=film&tmdb_id=1396";
    let art: MediaArt = app.ok(Method::GET, uri, Value::Null).await;
    assert!(art.covers[0].url.ends_with("/film.jpg") && art.banners.is_empty());
}

/// The account page shows a key and an access token, and whoever copies either finds that it works.
#[tokio::test]
async fn tmdb_takes_a_key_or_a_token_and_says_when_neither_is_right() {
    let search = "/api/films/search?q=matrix";
    let app = TestApp::with_credentials(Credentials::default()).await;
    let (status, _) = app.send(Method::GET, search, Body::empty()).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let app = TestApp::with_credentials(Credentials {
        tmdb_key: Some("eyJh.eyJz.c2ln".into()),
        ..Credentials::default()
    })
    .await;
    Mock::given(method("GET"))
        .and(path("/tmdb/search/movie"))
        .and(has_header("Authorization", "Bearer eyJh.eyJz.c2ln"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "results": [] })))
        .mount(&app.providers)
        .await;
    let found: Vec<FilmResult> = app.ok(Method::GET, search, Value::Null).await;
    assert!(found.is_empty());

    let app = TestApp::new().await;
    Mock::given(method("GET"))
        .and(path("/tmdb/search/movie"))
        .respond_with(ResponseTemplate::new(401).set_body_json(
            json!({ "status_code": 7, "status_message": "Invalid API key", "success": false }),
        ))
        .mount(&app.providers)
        .await;
    let (status, body) = app.send(Method::GET, search, Body::empty()).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    let said = String::from_utf8_lossy(&body);
    assert!(said.contains("credentials") && !said.contains("tmdb-key"));
}

/// As domain rule 1 for games: watching one to its end is recorded only by the user.
#[tokio::test]
async fn films_and_series_are_added_by_hand_and_watched_ones_are_recorded_explicitly() {
    let app = TestApp::new().await;
    let series: Series = app
        .ok(
            Method::POST,
            "/api/series",
            json!({ "title": "Breaking Bad", "status": "watching", "episodes": 62,
                    "seasons": [7, 13, 13, 13, 16], "network": " AMC ",
                    "genres": ["Drama"], "tmdb_id": 1396 }),
        )
        .await;
    assert_eq!(series.data.status, Some(SeriesStatus::Watching));
    assert_eq!(series.data.network.as_deref(), Some("AMC"));
    let uri = format!("/api/series/{}", series.id);
    let mut input = series.data.clone();
    input.progress = 8;
    let counted: Series = app.ok(Method::PUT, &uri, json!(input)).await;
    assert_eq!(counted.data.place_of(8), Some((2, 1)));

    // The film of the same number is another.
    let film: Film = app
        .ok(
            Method::POST,
            "/api/films",
            json!({ "title": "Mirror", "status": "planning", "minutes": 107, "studio": "  ",
                    "tmdb_id": 1396 }),
        )
        .await;
    assert_eq!((film.data.minutes, &film.data.studio), (Some(107), &None));
    let mut input_of_film = film.data.clone();
    input_of_film.status = Some(FilmStatus::Watching);
    let film_uri = format!("/api/films/{}", film.id);
    let film: Film = app.ok(Method::PUT, &film_uri, json!(input_of_film)).await;
    assert_eq!(film.data.status, Some(FilmStatus::Watching));

    let mut too_far = input.clone();
    too_far.progress = 63;
    for (verb, uri, body) in [
        (Method::PUT, uri.as_str(), json!(too_far)),
        (
            Method::POST,
            "/api/series",
            json!({ "title": "x", "episodes": 0 }),
        ),
        // There already.
        (Method::POST, "/api/series", json!(input)),
        (Method::POST, "/api/films", json!(film.data)),
        (
            Method::POST,
            "/api/series-watches",
            json!({ "series_id": series.id, "rating": 11 }),
        ),
    ] {
        let (status, _) = app.send(verb, uri, Body::from(body.to_string())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }

    let mut watch: SeriesWatchEntry = app
        .ok(
            Method::POST,
            "/api/series-watches",
            json!({ "series_id": series.id, "finished_on": "2026-12-01", "rating": 9 }),
        )
        .await;
    watch.data.rating = Some(10);
    let watch_uri = format!("/api/series-watches/{}", watch.id);
    let watch: SeriesWatchEntry = app.ok(Method::PUT, &watch_uri, json!(watch.data)).await;
    let library = app.library().await;
    assert_eq!(library.series_watches, std::slice::from_ref(&watch));
    let after = &library.series[0].data;
    assert_eq!((after.status, after.progress), (None, 0));
    // The film is where it was.
    assert_eq!(library.films, std::slice::from_ref(&film));
    assert!(library.film_watches.is_empty());

    let mut film_watch: FilmWatchEntry = app
        .ok(
            Method::POST,
            "/api/film-watches",
            json!({ "film_id": film.id, "finished_on": "2026-12-02", "rating": 7 }),
        )
        .await;
    film_watch.data.notes = "Zerkalo".into();
    let film_watch_uri = format!("/api/film-watches/{}", film_watch.id);
    let film_watch: FilmWatchEntry = app
        .ok(Method::PUT, &film_watch_uri, json!(film_watch.data))
        .await;
    let library = app.library().await;
    assert_eq!(library.film_watches, [film_watch]);
    assert_eq!(library.films[0].data.status, None);
    assert_eq!(library.series_watches, [watch]);
    // Nothing of the anime or the games moved.
    assert!(library.watched.is_empty() && library.finished.is_empty());

    let backup: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    assert_eq!((backup.series.len(), backup.series_watches.len()), (1, 1));
    assert_eq!((backup.films.len(), backup.film_watches.len()), (1, 1));
    let other = TestApp::new().await;
    let body = serde_json::to_string(&backup).unwrap();
    let (status, _) = other.send(Method::POST, "/api/restore", body.into()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let mut restored: Backup = other.ok(Method::GET, "/api/backup", Value::Null).await;
    restored.created_at = backup.created_at;
    assert_eq!(restored, backup);

    for uri in [&watch_uri, &film_watch_uri] {
        let (status, _) = app.send(Method::DELETE, uri, Body::empty()).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    let library = app.library().await;
    assert!(library.series_watches.is_empty() && library.film_watches.is_empty());
}

#[tokio::test]
async fn a_removed_film_comes_back_with_its_watches_and_images() {
    let app = TestApp::new().await;
    let film: Film = app
        .ok(
            Method::POST,
            "/api/films",
            json!({ "title": "Matrix", "tmdb_id": 603 }),
        )
        .await;
    let _: FilmWatchEntry = app
        .ok(
            Method::POST,
            "/api/film-watches",
            json!({ "film_id": film.id, "notes": "Bom" }),
        )
        .await;
    let _: GalleryImage = app
        .ok(
            Method::POST,
            &format!("/api/{}", GalleryOwner::Film(film.id).route()),
            json!({ "hash": "a".repeat(64), "format": "png" }),
        )
        .await;
    let before: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    let removed = RemovedFilm {
        film: before.films[0].clone(),
        watched: before.film_watches.clone(),
        gallery: before.gallery.clone(),
    };
    let uri = format!("/api/films/{}", film.id);
    let (status, _) = app.send(Method::DELETE, &uri, Body::empty()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let gone = app.library().await;
    assert!(gone.films.is_empty() && gone.film_watches.is_empty() && gone.gallery.is_empty());

    let restore = "/api/films/restore";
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

#[tokio::test]
async fn a_removed_series_comes_back_with_its_watches_and_images() {
    let app = TestApp::new().await;
    let series: Series = app
        .ok(
            Method::POST,
            "/api/series",
            json!({ "title": "Severance", "tmdb_id": 95396 }),
        )
        .await;
    let _: SeriesWatchEntry = app
        .ok(
            Method::POST,
            "/api/series-watches",
            json!({ "series_id": series.id, "notes": "Bom" }),
        )
        .await;
    let _: GalleryImage = app
        .ok(
            Method::POST,
            &format!("/api/{}", GalleryOwner::Series(series.id).route()),
            json!({ "hash": "a".repeat(64), "format": "png" }),
        )
        .await;
    let before: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    let removed = RemovedSeries {
        series: before.series[0].clone(),
        watched: before.series_watches.clone(),
        gallery: before.gallery.clone(),
    };
    let uri = format!("/api/series/{}", series.id);
    let (status, _) = app.send(Method::DELETE, &uri, Body::empty()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let gone = app.library().await;
    assert!(gone.series.is_empty() && gone.series_watches.is_empty() && gone.gallery.is_empty());

    let restore = "/api/series/restore";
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
