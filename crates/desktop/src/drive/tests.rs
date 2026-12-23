use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use serde_json::json;
use wiremock::{
    Mock, MockServer, Request, Respond, ResponseTemplate,
    matchers::{any, body_string_contains, method, path},
};

use super::*;

/// What a file of the Drive below holds: its folder, its name and its bytes.
#[derive(Clone, Default)]
struct Stored {
    parent: String,
    name: String,
    is_folder: bool,
    bytes: Vec<u8>,
}

/// A Drive in memory, that answers as Google's does what the app asks of it.
#[derive(Clone, Default)]
struct FakeDrive {
    files: Arc<Mutex<BTreeMap<String, Stored>>>,
    /// How many files arrived.
    uploads: Arc<Mutex<Vec<String>>>,
}

impl FakeDrive {
    fn add(&self, parent: &str, name: &str, bytes: &[u8]) {
        let mut files = self.files.lock().unwrap();
        let id = format!("id{}", files.len());
        let file = Stored {
            parent: parent.into(),
            name: name.into(),
            is_folder: false,
            bytes: bytes.into(),
        };
        files.insert(id, file);
    }

    fn id_of(&self, name: &str) -> Option<String> {
        let files = self.files.lock().unwrap();
        (files.iter())
            .find(|(_, file)| file.name == name)
            .map(|(id, _)| id.clone())
    }

    fn names_in(&self, folder: &str) -> Vec<String> {
        let parent = self.id_of(folder).unwrap();
        let files = self.files.lock().unwrap();
        let mut names: Vec<_> = (files.values())
            .filter(|file| file.parent == parent)
            .map(|file| file.name.clone())
            .collect();
        names.sort();
        names
    }

    fn take_uploads(&self) -> Vec<String> {
        std::mem::take(&mut self.uploads.lock().unwrap())
    }
}

impl Respond for FakeDrive {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let mut files = self.files.lock().unwrap();
        let path = request.url.path();
        let query: BTreeMap<_, _> = request.url.query_pairs().into_owned().collect();
        let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
        let ok = |body: Value| ResponseTemplate::new(200).set_body_json(body);
        if let Some(id) = path.strip_prefix("/session/") {
            let file = files.get_mut(id).unwrap();
            file.bytes = request.body.clone();
            self.uploads.lock().unwrap().push(file.name.clone());
            return ok(json!({ "id": id }));
        }
        assert_eq!(request.headers["authorization"], "Bearer access");
        let session = |id: &str| {
            let host = request.headers["host"].to_str().unwrap();
            ResponseTemplate::new(200)
                .insert_header("Location", format!("http://{host}/session/{id}"))
        };
        let new = Stored {
            parent: body["parents"][0].as_str().unwrap_or("root").into(),
            name: body["name"].as_str().unwrap_or_default().into(),
            is_folder: body["mimeType"] == "application/vnd.google-apps.folder",
            bytes: Vec::new(),
        };
        let next = format!("id{}", files.len());
        match (request.method.as_str(), path) {
            ("GET", "/drive/v3/about") => ok(json!({ "user": { "emailAddress": "me@test" } })),
            ("GET", "/drive/v3/files") => {
                let query = &query["q"];
                assert!(query.ends_with("and trashed = false"));
                let found: Vec<_> = (files.iter())
                    .filter(|(_, file)| {
                        !query.contains("in parents")
                            || query.contains(&format!("'{}' in parents", file.parent))
                    })
                    .filter(|(_, file)| {
                        !query.contains("name =")
                            || (file.is_folder
                                && query.contains(&format!("name = '{}'", file.name)))
                    })
                    .map(|(id, file)| {
                        json!({
                            "id": id, "name": file.name, "size": file.bytes.len().to_string(),
                            "modifiedTime": "2026-12-23T12:00:00.000Z",
                        })
                    })
                    .collect();
                ok(json!({ "files": found }))
            }
            ("POST", "/drive/v3/files") => {
                files.insert(next.clone(), new);
                ok(json!({ "id": next }))
            }
            ("POST", "/upload/drive/v3/files") => {
                files.insert(next.clone(), new);
                session(&next)
            }
            ("PATCH", path) => match path.strip_prefix("/upload/drive/v3/files/") {
                Some(id) => session(id),
                None => {
                    assert_eq!(body, json!({ "trashed": true }));
                    files
                        .get_mut(path.rsplit('/').next().unwrap())
                        .unwrap()
                        .parent = "bin".into();
                    ok(json!({}))
                }
            },
            ("GET", path) => {
                let file = &files[path.rsplit('/').next().unwrap()];
                ResponseTemplate::new(200).set_body_bytes(file.bytes.clone())
            }
            other => panic!("unexpected {other:?}"),
        }
    }
}

fn at(server: &MockServer) -> Drive {
    Drive::new(Endpoints {
        sign_in: format!("{}/sign-in", server.uri()),
        token: format!("{}/token", server.uri()),
        revoke: format!("{}/revoke", server.uri()),
        api: server.uri(),
    })
}

fn parcel(name: &str, content: &str, images: &[(&str, &PathBuf)]) -> Parcel {
    Parcel {
        name: name.into(),
        content: content.into(),
        images: (images.iter())
            .map(|(name, path)| ((*name).into(), (*path).clone()))
            .collect(),
        pictures: Vec::new(),
    }
}

#[tokio::test]
async fn sends_each_image_once_and_one_copy_a_day() {
    let server = MockServer::start().await;
    let google = FakeDrive::default();
    Mock::given(any())
        .respond_with(google.clone())
        .mount(&server)
        .await;
    let drive = at(&server);
    let files = drive.files("access".into());
    let image = std::env::temp_dir().join(format!("uroboros-drive-{}.png", std::process::id()));
    std::fs::write(&image, b"shot").unwrap();
    let gone = image.with_extension("gone");
    assert_eq!(drive.copies_in(&files).await.unwrap(), []);

    let today = "uroboros-2026-12-23-PC.json";
    let images = [("a.png", &image), ("gone.png", &gone)];
    let first = parcel(today, "one", &images);
    drive.deliver(&files, first, &|| true).await.unwrap();
    // The images are there before the copy that names them. One that is not here holds up nothing.
    assert_eq!(google.take_uploads(), ["a.png", today]);

    let again = parcel(today, "two", &images[..1]);
    drive.deliver(&files, again, &|| true).await.unwrap();
    assert_eq!(google.take_uploads(), [today]);
    assert_eq!(google.names_in(BACKUPS), [today]);

    let copies = drive.copies_in(&files).await.unwrap();
    assert_eq!(copies.len(), 1);
    assert_eq!(copies[0].device, "PC");
    let content = files.download(&copies[0].file, 10).await.unwrap();
    assert_eq!(content, b"two");
    assert!(files.download(&copies[0].file, 2).await.is_err());

    // Disconnected in the middle, nothing else goes.
    let late = parcel("uroboros-2026-12-24-PC.json", "three", &images[..1]);
    let stopped = drive.deliver(&files, late, &|| false).await;
    assert_eq!(stopped, Err(Error::Disconnected));
    assert!(google.take_uploads().is_empty());
    std::fs::remove_file(image).unwrap();
}

#[tokio::test]
async fn bins_only_the_oldest_copies_of_this_computer() {
    let server = MockServer::start().await;
    let google = FakeDrive::default();
    Mock::given(any())
        .respond_with(google.clone())
        .mount(&server)
        .await;
    let drive = at(&server);
    let files = drive.files("access".into());
    let root = files.folder(ROOT, None).await.unwrap();
    let backups = files.folder(BACKUPS, Some(&root)).await.unwrap();
    for day in 1..=30 {
        google.add(&backups, &format!("uroboros-2026-11-{day:02}-PC.json"), b"");
    }
    google.add(&backups, "uroboros-2020-01-01-OLD-PC.json", b"");
    google.add(&backups, "meu arquivo.json", b"");
    let latest = parcel("uroboros-2026-12-23-PC.json", "now", &[]);
    drive.deliver(&files, latest, &|| true).await.unwrap();
    let names = google.names_in(BACKUPS);
    assert_eq!(names.len(), KEPT + 2);
    assert!(!names.contains(&"uroboros-2026-11-01-PC.json".to_owned()));
    assert!(names.contains(&"uroboros-2026-11-02-PC.json".to_owned()));
    assert!(names.contains(&"uroboros-2020-01-01-OLD-PC.json".to_owned()));
    assert!(names.contains(&"meu arquivo.json".to_owned()));
}

#[tokio::test]
async fn signs_in_through_the_browser() {
    let server = MockServer::start().await;
    let tokens = json!({
        "access_token": "access", "refresh_token": "refresh", "expires_in": 3599,
        "scope": "https://www.googleapis.com/auth/drive.file",
    });
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("code=4%2Fcode"))
        .and(body_string_contains("client_secret=secret"))
        .and(body_string_contains("code_verifier="))
        .respond_with(ResponseTemplate::new(200).set_body_json(tokens))
        .expect(1)
        .mount(&server)
        .await;
    let drive = at(&server);
    let login = Login::start(&drive.endpoints, "client", "secret")
        .await
        .unwrap();
    let (page, signed) = {
        let probe = login.url.clone();
        let answer = async {
            let url = reqwest::Url::parse(&probe).unwrap();
            let query: BTreeMap<_, _> = url.query_pairs().into_owned().collect();
            let back = |rest: &str| format!("{}/{rest}", query["redirect_uri"]);
            assert_eq!(query["code_challenge_method"], "S256");
            assert_eq!(
                reqwest::get(back("favicon.ico")).await.unwrap().status(),
                404
            );
            let good = back(&format!("?state={}&code=4%2Fcode", query["state"]));
            reqwest::get(good).await.unwrap().text().await.unwrap()
        };
        tokio::join!(answer, login.finish(&drive.http, &drive.endpoints))
    };
    assert!(page.contains("voltar ao Uroboros"));
    let (keys, token) = signed.unwrap();
    assert_eq!(
        (keys.refresh_token.as_str(), token.as_str()),
        ("refresh", "access")
    );
    assert!(keys.is_connected());
}

#[tokio::test]
async fn says_when_the_access_is_over() {
    let server = MockServer::start().await;
    let body = json!({ "error": "invalid_grant", "error_description": "Token has been revoked." });
    Mock::given(path("/token"))
        .respond_with(ResponseTemplate::new(400).set_body_json(body))
        .mount(&server)
        .await;
    let drive = at(&server);
    let keys = Keys {
        refresh_token: "old".into(),
        ..Keys::default()
    };
    let answer = auth::refresh(&drive.http, &drive.endpoints, &keys).await;
    assert_eq!(answer, Err(Error::Expired));
}

#[test]
fn explains_what_google_refused() {
    let drive =
        |reason: &str| json!({ "error": { "message": "No.", "errors": [{ "reason": reason }] } });
    let refused = |body: &Value| refusal(StatusCode::FORBIDDEN, body);
    assert_eq!(refused(&drive("storageQuotaExceeded")), Error::Full);
    assert_eq!(refused(&drive("accessNotConfigured")), Error::ApiOff);
    assert_eq!(refused(&drive("other")), Error::Refused("No.".into()));
    assert_eq!(
        refused(&json!({ "error": "invalid_client" })),
        Error::WrongClient
    );
    assert_eq!(
        refused(&Value::Null),
        Error::Refused("403 Forbidden".into())
    );
}

#[test]
fn names_a_copy_by_its_day_and_computer() {
    let day = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
    let name = file_name(day, &device_named("Sala de João"));
    assert_eq!(name, "uroboros-2026-12-23-Sala-de-João.json");
    assert_eq!(named(&name), Some((day, "Sala-de-João")));
    assert_eq!(device_named(""), "computador");
    assert_eq!(named("uroboros-2026-12-23-101010.txt"), None);
    assert_eq!(named("uroboros-2026-12-23.json"), None);
    assert_eq!(named("outro.json"), None);
}

#[test]
fn the_same_catalogue_has_the_same_fingerprint() {
    let backup = |at: &str, window: i32, games: &str| {
        fingerprint(&format!(
            r#"{{"created_at":"{at}","games":[{games}],"desktop":{{"friends_window":[{window}],"theme":"carbon"}}}}"#
        ))
    };
    assert_eq!(backup("2026-12-23", 1, "1"), backup("2026-12-24", 2, "1"));
    assert_ne!(backup("2026-12-23", 1, "1"), backup("2026-12-23", 1, "2"));
}

#[test]
fn speaks_up_only_about_what_the_user_can_fix() {
    let now = Utc::now();
    let fine = Status {
        account: Some("me".into()),
        ..Status::default()
    };
    let failing = |error: Error, days: i64| Status {
        error: Some(error),
        failing_since: Some(now - chrono::TimeDelta::days(days)),
        ..fine.clone()
    };
    let said = |before: &Status, status: &Status| notice(before, status, now);
    let connecting = Status {
        connecting: true,
        ..Status::default()
    };
    assert!(matches!(said(&connecting, &fine), Some(Ok(_))));
    assert!(matches!(
        said(&fine, &failing(Error::Expired, 0)),
        Some(Err(_))
    ));
    let expired = failing(Error::Expired, 0);
    assert_eq!(said(&expired, &expired), None);
    // Out of the internet for an hour, then for days: it is said once.
    let (soon, late) = (
        failing(Error::Unreachable, 0),
        failing(Error::Unreachable, 4),
    );
    assert_eq!(said(&fine, &soon), None);
    assert!(matches!(said(&soon, &late), Some(Err(_))));
    assert_eq!(said(&late, &late), None);
    // Disconnected, there is nothing to fix.
    assert_eq!(said(&late, &Status::default()), None);
}
