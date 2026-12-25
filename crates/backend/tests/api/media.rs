//! Anime and manga: AniList, MyAnimeList, and what was watched and read.

use super::*;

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
    assert_eq!(backup.version, 7);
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

/// AniList's covers are its own crops: with a Client ID of MyAnimeList, the published one stands in
/// wherever MyAnimeList has it, in a search as in the details of one.
#[tokio::test]
async fn the_cover_of_myanimelist_stands_in_for_the_one_of_anilist() {
    let app = TestApp::new().await;
    let frieren = anilist_media(154587, Some("Frieren"), "Sousou no Frieren");
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .and(body_string_contains("Page"))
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
    Mock::given(method("GET"))
        .and(path("/mal/anime/155587"))
        .and(query_param("fields", "main_picture"))
        .and(has_header("x-mal-client-id", "mal-client"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 155587, "title": "Sousou no Frieren",
            "main_picture": { "medium": "https://cdn.myanimelist.net/m.jpg",
                              "large": "https://cdn.myanimelist.net/l.jpg" }
        })))
        .expect(2)
        .mount(&app.providers)
        .await;
    // MyAnimeList does not have the second: AniList's cover stays.
    Mock::given(method("GET"))
        .and(path("/mal/anime/1001"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&app.providers)
        .await;

    let found: Vec<AnimeResult> = app
        .ok(Method::GET, "/api/anime/search?q=frieren", Value::Null)
        .await;
    let covers: Vec<Option<&str>> = (found.iter())
        .map(|anime| anime.cover_url.as_deref())
        .collect();
    assert_eq!(
        covers,
        [
            Some("https://cdn.myanimelist.net/l.jpg"),
            Some("https://s4.anilist.co/xl.jpg")
        ]
    );
    let one: AnimeResult = app
        .ok(Method::GET, "/api/anime/anilist/154587", Value::Null)
        .await;
    assert_eq!(
        one.cover_url.as_deref(),
        Some("https://cdn.myanimelist.net/l.jpg")
    );
    // The rest is still what AniList says.
    assert_eq!(one.source, MediaSource::Anilist);
    assert_eq!(
        one.banner_url.as_deref(),
        Some("https://s4.anilist.co/banner.jpg")
    );
}

/// Every cover and banner the sites have, to choose from: MyAnimeList's as published first, then
/// Kitsu's, then AniList's.
#[tokio::test]
async fn offers_the_covers_and_banners_of_every_site() {
    let app = TestApp::new().await;
    let frieren = anilist_media(154587, Some("Frieren"), "Sousou no Frieren");
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .and(body_partial_json(json!({ "variables": { "id": 154587 } })))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "data": { "Media": frieren } })),
        )
        .mount(&app.providers)
        .await;
    Mock::given(method("GET"))
        .and(path("/mal/anime/155587"))
        .and(query_param("fields", "main_picture,pictures"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 155587, "title": "Sousou no Frieren",
            "main_picture": { "large": "https://cdn.myanimelist.net/1l.jpg" },
            "pictures": [
                { "large": "https://cdn.myanimelist.net/1l.jpg" },
                { "medium": "https://cdn.myanimelist.net/2.jpg" }
            ]
        })))
        .mount(&app.providers)
        .await;
    Mock::given(method("GET"))
        .and(path("/kitsu/mappings"))
        .and(query_param("filter[externalSite]", "myanimelist/anime"))
        .and(query_param("filter[externalId]", "155587"))
        .and(has_header("accept", "application/vnd.api+json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{ "id": "1", "type": "mappings" }],
            "included": [{ "id": "46474", "type": "anime", "attributes": {
                "posterImage": { "large": "https://media.kitsu.app/poster.jpg" },
                "coverImage": { "large": "https://media.kitsu.app/banner.jpg" }
            } }]
        })))
        .mount(&app.providers)
        .await;

    let art: MediaArt = app
        .ok(
            Method::GET,
            "/api/media/art?kind=anime&anilist_id=154587&mal_id=155587",
            Value::Null,
        )
        .await;
    let urls = |pictures: &[MediaPicture]| -> Vec<(String, MediaArtSource)> {
        (pictures.iter())
            .map(|picture| (picture.url.clone(), picture.source))
            .collect()
    };
    assert_eq!(
        urls(&art.covers),
        [
            (
                "https://cdn.myanimelist.net/1l.jpg".into(),
                MediaArtSource::Mal
            ),
            (
                "https://cdn.myanimelist.net/2.jpg".into(),
                MediaArtSource::Mal
            ),
            (
                "https://media.kitsu.app/poster.jpg".into(),
                MediaArtSource::Kitsu
            ),
            (
                "https://s4.anilist.co/xl.jpg".into(),
                MediaArtSource::Anilist
            ),
        ]
    );
    assert_eq!(
        urls(&art.banners),
        [
            (
                "https://s4.anilist.co/banner.jpg".into(),
                MediaArtSource::Anilist
            ),
            (
                "https://media.kitsu.app/banner.jpg".into(),
                MediaArtSource::Kitsu
            ),
        ]
    );
}

/// Those of the catalogue with AniList's cover take MyAnimeList's when asked; the rest stays.
#[tokio::test]
async fn switches_the_covers_of_anilist_to_those_of_myanimelist() {
    let app = TestApp::new().await;
    let add = |title: &str, cover: &str, mal_id: Option<i64>| json!({ "title": title, "cover_url": cover, "mal_id": mal_id });
    let anilist: Anime = app
        .ok(
            Method::POST,
            "/api/anime",
            add(
                "Frieren",
                "https://s4.anilist.co/file/frieren.jpg",
                Some(52991),
            ),
        )
        .await;
    let chosen: Anime = app
        .ok(
            Method::POST,
            "/api/anime",
            add("Bebop", "https://cdn.myanimelist.net/bebop.jpg", Some(1)),
        )
        .await;
    let unknown: Anime = app
        .ok(
            Method::POST,
            "/api/anime",
            add("Only AniList", "https://s4.anilist.co/file/only.jpg", None),
        )
        .await;
    Mock::given(method("GET"))
        .and(path("/mal/anime/52991"))
        .and(query_param("fields", "main_picture"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 52991, "title": "Sousou no Frieren",
            "main_picture": { "large": "https://cdn.myanimelist.net/frieren.jpg" }
        })))
        .expect(1)
        .mount(&app.providers)
        .await;

    let switched: CoversSwitched = app
        .ok(Method::POST, "/api/media/covers/mal", Value::Null)
        .await;
    assert_eq!(
        switched,
        CoversSwitched {
            checked: 1,
            changed: 1
        }
    );
    let library = app.library().await;
    let cover = |id: i64| {
        (library.anime.iter())
            .find(|anime| anime.id == id)
            .and_then(|anime| anime.data.cover_url.clone())
    };
    assert_eq!(
        cover(anilist.id).as_deref(),
        Some("https://cdn.myanimelist.net/frieren.jpg")
    );
    assert_eq!(
        cover(chosen.id).as_deref(),
        Some("https://cdn.myanimelist.net/bebop.jpg")
    );
    assert_eq!(
        cover(unknown.id).as_deref(),
        Some("https://s4.anilist.co/file/only.jpg")
    );

    // Without its Client ID, MyAnimeList cannot be asked.
    let without = TestApp::with_credentials(Credentials::default()).await;
    let (status, _) = without
        .send(Method::POST, "/api/media/covers/mal", Body::empty())
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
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
async fn a_removed_anime_or_manga_comes_back_with_its_records() {
    let app = TestApp::new().await;
    let anime: Anime = app
        .ok(
            Method::POST,
            "/api/anime",
            json!({ "title": "Mushishi", "episodes": 26, "anilist_id": 457, "mal_id": 457 }),
        )
        .await;
    let manga: Manga = app
        .ok(
            Method::POST,
            "/api/manga",
            json!({ "title": "Vagabond", "chapters": 327, "anilist_id": 30656 }),
        )
        .await;
    for day in ["2024-05-01", "2026-05-01"] {
        let _: WatchEntry = app
            .ok(
                Method::POST,
                "/api/watched",
                json!({ "anime_id": anime.id, "finished_on": day, "rating": 9, "notes": "Bom" }),
            )
            .await;
        let _: ReadEntry = app
            .ok(
                Method::POST,
                "/api/read",
                json!({ "manga_id": manga.id, "finished_on": day, "rating": 10 }),
            )
            .await;
    }
    // Begun again, so that where it stands comes back too.
    let mut again = manga.data.clone();
    again.status = Some(MangaStatus::Reading);
    again.progress = 120;
    let manga_uri = format!("/api/manga/{}", manga.id);
    let _: Manga = app.ok(Method::PUT, &manga_uri, json!(again)).await;

    for owner in [GalleryOwner::Anime(anime.id), GalleryOwner::Manga(manga.id)] {
        let _: GalleryImage = app
            .ok(
                Method::POST,
                &format!("/api/{}", owner.route()),
                json!({ "hash": "a".repeat(64), "format": "png" }),
            )
            .await;
    }

    let before: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    let removed_anime = RemovedAnime {
        anime: before.anime[0].clone(),
        watched: before.watched.clone(),
        // Only its own come back with it, whatever is handed in.
        gallery: before.gallery.clone(),
    };
    let removed_manga = RemovedManga {
        manga: before.manga[0].clone(),
        read: before.read.clone(),
        gallery: before.gallery.clone(),
    };
    assert_eq!((before.watched.len(), before.read.len()), (2, 2));
    let anime_uri = format!("/api/anime/{}", anime.id);
    for uri in [&anime_uri, &manga_uri] {
        let (status, _) = app.send(Method::DELETE, uri, Body::empty()).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    let gone = app.library().await;
    assert!(gone.anime.is_empty() && gone.watched.is_empty());
    assert!(gone.manga.is_empty() && gone.read.is_empty() && gone.gallery.is_empty());

    let undo = [
        ("/api/anime/restore", json!(removed_anime)),
        ("/api/manga/restore", json!(removed_manga)),
    ];
    for (uri, body) in &undo {
        let (status, _) = app.send(Method::POST, uri, body.to_string().into()).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{uri}");
    }
    let mut after: Backup = app.ok(Method::GET, "/api/backup", Value::Null).await;
    after.created_at = before.created_at;
    assert_eq!(after, before);

    // Added again by its id on MyAnimeList alone, it is there already too.
    let (status, _) = app.send(Method::DELETE, &anime_uri, Body::empty()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let _: Anime = app
        .ok(
            Method::POST,
            "/api/anime",
            json!({ "title": "Mushishi", "mal_id": 457 }),
        )
        .await;
    // There already, it is not put beside itself.
    for (uri, body) in &undo {
        let (status, _) = app.send(Method::POST, uri, body.to_string().into()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{uri}");
    }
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

/// The next episode and what goes on from an anime, for those AniList is known to have and for
/// those only MyAnimeList named.
#[tokio::test]
async fn tells_the_next_episode_and_what_continues_an_anime() {
    let app = TestApp::new().await;
    let none: Vec<AnimeOutlook> = app.ok(Method::POST, "/api/anime/outlook", json!([1])).await;
    // Nothing to ask about, so nothing was asked.
    assert!(none.is_empty());
    let mut ids = Vec::new();
    for input in [
        json!({ "title": "Frieren", "anilist_id": 154587, "mal_id": 52991 }),
        json!({ "title": "From MyAnimeList", "mal_id": 21 }),
        json!({ "title": "By name" }),
    ] {
        let anime: Anime = app.ok(Method::POST, "/api/anime", input).await;
        ids.push(anime.id);
    }
    let related = |id: i64, kind: &str, status: &str, start: Value| {
        json!({ "id": id, "idMal": null, "type": kind, "status": status, "format": "TV",
                "isAdult": false, "title": { "romaji": format!("Part {id}") },
                "startDate": start, "coverImage": { "large": "https://s4.anilist.co/l.jpg" } })
    };
    let undated = json!({ "year": null, "month": null, "day": null });
    let edges = json!([
        { "relationType": "SEQUEL", "node": related(3, "ANIME", "NOT_YET_RELEASED", undated.clone()) },
        { "relationType": "SEQUEL", "node": related(2, "ANIME", "NOT_YET_RELEASED",
                                                    json!({ "year": 2027, "month": 4, "day": null })) },
        { "relationType": "SEQUEL", "node": related(4, "ANIME", "CANCELLED", undated.clone()) },
        { "relationType": "SEQUEL", "node": related(5, "MANGA", "RELEASING", undated.clone()) },
        { "relationType": "PREQUEL", "node": related(6, "ANIME", "FINISHED", undated) },
    ]);
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .and(body_string_contains("id_in: $ids"))
        .and(body_partial_json(
            json!({ "variables": { "ids": [154587] } }),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": { "Page": { "media": [{
                "id": 154587, "idMal": 52991, "status": "FINISHED", "episodes": 28,
                "nextAiringEpisode": null, "relations": { "edges": edges }
            }] } }
        })))
        .expect(1)
        .mount(&app.providers)
        .await;
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .and(body_string_contains("idMal_in: $ids"))
        .and(body_partial_json(json!({ "variables": { "ids": [21] } })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": { "Page": { "media": [{
                "id": 900, "idMal": 21, "status": "RELEASING", "episodes": null,
                "nextAiringEpisode": { "episode": 8, "airingAt": 1798985760 },
                "relations": { "edges": [] }
            }] } }
        })))
        .expect(1)
        .mount(&app.providers)
        .await;

    let outlooks: Vec<AnimeOutlook> = app.ok(Method::POST, "/api/anime/outlook", json!(ids)).await;
    let [frieren, airing] = outlooks.as_slice() else {
        panic!("one for each that a site has: {outlooks:?}");
    };
    assert_eq!((frieren.anime_id, frieren.aired), (ids[0], Some(28)));
    assert!(frieren.next_episode.is_none());
    // The manga, the prequel and the cancelled one are left out, and what has a date comes first.
    let sequels: Vec<_> = (frieren.sequels.iter())
        .map(|sequel| (sequel.anilist_id, sequel.title.as_str(), sequel.stage))
        .collect();
    assert_eq!(
        sequels,
        [
            (2, "Part 2", MediaStage::Announced),
            (3, "Part 3", MediaStage::Announced)
        ]
    );
    let starts = frieren.sequels[0].starts.unwrap();
    assert_eq!(starts.precision, DatePrecision::Month);

    assert_eq!((airing.anime_id, airing.aired), (ids[1], Some(7)));
    let next = airing.next_episode.unwrap();
    assert_eq!((next.number, next.airs_at.timestamp()), (8, 1_798_985_760));
    // It airs while the app is open, without asking again.
    let before = next.airs_at - chrono::TimeDelta::minutes(1);
    assert_eq!(
        (airing.aired_by(before), airing.coming(before)),
        (Some(7), Some(next))
    );
    assert_eq!(
        (airing.aired_by(next.airs_at), airing.coming(next.airs_at)),
        (Some(8), None)
    );
}

#[tokio::test]
async fn tells_what_is_tied_to_an_anime_and_what_it_was_made_from() {
    let app = TestApp::new().await;
    let related = |id: i64, kind: &str, format: &str, status: &str, year: Value| {
        json!({ "id": id, "idMal": id * 10, "type": kind, "status": status, "format": format,
                "countryOfOrigin": "JP", "isAdult": false,
                "title": { "romaji": format!("Work {id}") },
                "startDate": { "year": year, "month": null, "day": null },
                "coverImage": { "large": "https://s4.anilist.co/l.jpg" } })
    };
    let edges = json!([
        { "relationType": "OTHER", "node": related(7, "ANIME", "ONA", "FINISHED", json!(2023)) },
        { "relationType": "SEQUEL", "node": related(5, "ANIME", "TV", "NOT_YET_RELEASED", Value::Null) },
        { "relationType": "SEQUEL", "node": related(4, "ANIME", "TV", "FINISHED", json!(2026)) },
        { "relationType": "SOURCE", "node": related(3, "MANGA", "MANGA", "HIATUS", json!(2020)) },
        // Of a type AniList may add one day, and cancelled.
        { "relationType": "TWIN", "node": related(6, "MANGA", "NOVEL", "CANCELLED", json!(2022)) },
    ]);
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .and(body_string_contains("idMal: $id, type: ANIME"))
        .and(body_partial_json(json!({ "variables": { "id": 52991 } })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": { "Media": { "relations": { "edges": edges } } }
        })))
        .expect(1)
        .mount(&app.providers)
        .await;

    let works: Vec<RelatedWork> = app
        .ok(
            Method::GET,
            "/api/media/relations?kind=anime&mal_id=52991",
            Value::Null,
        )
        .await;
    let told: Vec<_> = (works.iter())
        .map(|work| (work.anilist_id, work.relation, work.stage))
        .collect();
    assert_eq!(
        told,
        [
            (3, Relation::Source, Some(MediaStage::Airing)),
            (4, Relation::Sequel, Some(MediaStage::Finished)),
            (5, Relation::Sequel, Some(MediaStage::Announced)),
            (6, Relation::Other, None),
            (7, Relation::Other, Some(MediaStage::Finished)),
        ]
    );
    assert_eq!(works[0].work, WorkFormat::Manga(Some(MangaFormat::Manga)));
    assert_eq!(works[0].mal_id, Some(30));
    assert_eq!(works[1].work.kind(), MediaKind::Anime);
}

#[tokio::test]
async fn nothing_is_tied_to_what_anilist_does_not_have() {
    let app = TestApp::new().await;
    Mock::given(method("POST"))
        .and(path("/anilist"))
        .and(body_string_contains("id: $id, type: MANGA"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({
            "errors": [{ "message": "Not Found.", "status": 404 }], "data": { "Media": null }
        })))
        .expect(1)
        .mount(&app.providers)
        .await;
    for asked in ["&anilist_id=1", ""] {
        let works: Vec<RelatedWork> = app
            .ok(
                Method::GET,
                &format!("/api/media/relations?kind=manga{asked}"),
                Value::Null,
            )
            .await;
        // On no site there is nobody to ask.
        assert!(works.is_empty());
    }
}
