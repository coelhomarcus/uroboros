//! The backup on the user's Google Drive: the same JSON as the copies of [`crate::backup`], with the
//! images of the gallery beside it, in a folder "Uroboros" the user sees and can open.
//!
//! ```text
//! Uroboros/
//!   backups/  uroboros-2026-12-23-<computer>.json, one a day, written again as the day goes
//!   gallery/  the images, named by their content, so each is sent once
//!   profile/  the pictures of the profiles
//! ```
//!
//! It is a copy, not a sync: nothing comes back unless the user restores it. Each computer writes only
//! its own files of `backups/` and bins only those, so that a new one never touches what it is there to
//! recover. Images are never deleted there: an older copy may name them.

mod auth;
mod files;

use std::{
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use chrono::{DateTime, Local, NaiveDate, Utc};
use reqwest::{Client, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use tokio::{sync::watch, task::AbortHandle};
use uroboros_shared::GalleryImage;

pub use auth::Keys;
use auth::Login;
use files::{File, Files};

use crate::{
    album,
    api::{Api, runtime},
    backup,
    config::{self, Config},
};

/// How often an open app sends what changed.
const EVERY: Duration = Duration::from_secs(60 * 60);
/// How soon it tries again without internet, as when the computer just woke up.
const RETRY: Duration = Duration::from_secs(10 * 60);
/// How many daily copies of this computer stay.
pub const KEPT: usize = 30;
/// A backup that fails for this long is worth a word.
const LATE: chrono::TimeDelta = chrono::TimeDelta::days(3);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
/// For one file, on a slow connection.
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(15 * 60);

const ROOT: &str = "Uroboros";
const BACKUPS: &str = "backups";
const GALLERY: &str = "gallery";
const PICTURES: &str = "profile";
const PREFIX: &str = "uroboros-";
/// The [`Record`], beside the config.
const RECORD_FILE: &str = "drive.json";
/// As much as a restore takes.
const MAX_JSON_BYTES: u64 = 64 * 1024 * 1024;

pub type Result<T> = std::result::Result<T, Error>;

/// Messages are shown to the user, hence the Portuguese.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("O Google Drive não está conectado.")]
    Disconnected,
    #[error("O Google encerrou o acesso. Conecte de novo.")]
    Expired,
    #[error("O acesso ao Drive não foi liberado na página do Google.")]
    Denied,
    #[error("O login não foi concluído a tempo. Tente de novo.")]
    TimedOut,
    #[error("Não foi possível falar com o Google. Confira a internet.")]
    Unreachable,
    #[error("O Google Drive está sem espaço.")]
    Full,
    #[error("Ative a Google Drive API no seu projeto do Google Cloud e tente de novo.")]
    ApiOff,
    #[error("O Google não reconheceu o Client ID ou o Client secret.")]
    WrongClient,
    #[error("O Google recusou: {0}")]
    Refused(String),
    #[error("{0}")]
    Other(String),
}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        // The address may hold what the user searched for or the key of an upload.
        let error = error.without_url();
        if error.is_decode() || error.is_builder() {
            Self::Other(format!("O Google respondeu o que não se esperava: {error}"))
        } else {
            tracing::warn!("cannot reach Google: {error}");
            Self::Unreachable
        }
    }
}

/// Where Google answers. Tests put a server of their own in its place.
struct Endpoints {
    sign_in: String,
    token: String,
    revoke: String,
    api: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            sign_in: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token: "https://oauth2.googleapis.com/token".into(),
            revoke: "https://oauth2.googleapis.com/revoke".into(),
            api: "https://www.googleapis.com".into(),
        }
    }
}

/// How the backup on Drive goes, for the screens.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    /// The account it goes to. None while disconnected.
    pub account: Option<String>,
    /// The browser is open for the user to sign in.
    pub connecting: bool,
    pub sending: bool,
    /// Which image is on its way, of how many.
    pub progress: Option<(usize, usize)>,
    pub sent_at: Option<DateTime<Utc>>,
    /// Why the last try failed. None once one works.
    pub error: Option<Error>,
    pub failing_since: Option<DateTime<Utc>>,
}

/// How the last tries went, kept for when the app opens again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    sent_at: Option<DateTime<Utc>>,
    /// The [`fingerprint`] of what was sent last, to send nothing while nothing changes.
    content: String,
    /// The first failure since one last worked.
    failing_since: Option<DateTime<Utc>>,
}

/// A copy the user can go back to.
#[derive(Debug, Clone, PartialEq)]
pub struct Copy {
    file: File,
    /// The computer it came from.
    pub device: String,
}

impl Copy {
    pub fn made_at(&self) -> DateTime<Utc> {
        self.file.modified_time
    }

    pub fn size(&self) -> u64 {
        self.file.size()
    }

    pub fn is_from_here(&self) -> bool {
        self.device == device()
    }
}

/// What goes to Drive in one go.
struct Parcel {
    name: String,
    content: String,
    images: Vec<(String, PathBuf)>,
    pictures: Vec<(String, PathBuf)>,
}

pub struct Drive {
    http: Client,
    endpoints: Endpoints,
    status: watch::Sender<Status>,
    /// One at a time: two would each make the file of the day.
    sending: tokio::sync::Mutex<()>,
    /// Goes up when the user connects or disconnects, so that what was under way stops.
    turn: AtomicU64,
    login: Mutex<Option<AbortHandle>>,
}

/// The one Drive of the app.
pub fn drive() -> &'static Drive {
    static DRIVE: OnceLock<Drive> = OnceLock::new();
    DRIVE.get_or_init(|| Drive::new(Endpoints::default()))
}

/// Sends what changed, now and then every hour, for as long as the app runs.
pub async fn run(api: Api) {
    let drive = drive();
    let keys = load_keys().await;
    let record = read_record().await;
    drive.status.send_modify(|status| {
        status.account = keys.is_connected().then_some(keys.account);
        status.sent_at = record.sent_at;
    });
    loop {
        let wait = match drive.send(&api, false).await {
            Err(Error::Unreachable) => RETRY,
            Err(error) => {
                tracing::warn!("cannot send the backup to Google Drive: {error}");
                EVERY
            }
            Ok(_) => EVERY,
        };
        tokio::time::sleep(wait).await;
    }
}

impl Drive {
    fn new(endpoints: Endpoints) -> Self {
        Self {
            http: Client::builder()
                .connect_timeout(Duration::from_secs(20))
                .build()
                .unwrap_or_default(),
            endpoints,
            status: watch::Sender::new(Status::default()),
            sending: tokio::sync::Mutex::new(()),
            turn: AtomicU64::new(0),
            login: Mutex::new(None),
        }
    }

    pub fn status(&self) -> watch::Receiver<Status> {
        self.status.subscribe()
    }

    /// Starts a sign-in and answers the page to open in the browser. How it ends shows in the
    /// status, wherever the user is by then; once in, the first backup goes.
    pub async fn connect(
        &'static self,
        api: Api,
        client_id: String,
        client_secret: String,
    ) -> Result<String> {
        self.cancel_login();
        let login = Login::start(&self.endpoints, &client_id, &client_secret).await?;
        let url = login.url.clone();
        self.status.send_modify(|status| {
            status.connecting = true;
            status.error = None;
        });
        let waiting = runtime().spawn(async move {
            let connected = self.sign_in(login).await;
            let is_connected = connected.is_ok();
            self.status.send_modify(|status| {
                status.connecting = false;
                match connected {
                    Ok(account) => {
                        status.account = Some(account);
                        status.sent_at = None;
                        status.error = None;
                        status.failing_since = None;
                    }
                    Err(error) => status.error = Some(error),
                }
            });
            if is_connected {
                // Apart, so that a sign-in cancelled later does not stop it.
                runtime().spawn(async move { self.send(&api, true).await });
            }
        });
        *self.login() = Some(waiting.abort_handle());
        Ok(url)
    }

    async fn sign_in(&self, login: Login) -> Result<String> {
        let (mut keys, token) = login.finish(&self.http, &self.endpoints).await?;
        keys.account = self.files(token).account().await?;
        let account = keys.account.clone();
        save_keys(keys).await?;
        self.turn.fetch_add(1, Ordering::SeqCst);
        forget_record().await;
        Ok(account)
    }

    pub fn cancel_login(&self) {
        if let Some(login) = self.login().take() {
            login.abort();
        }
        self.status.send_modify(|status| status.connecting = false);
    }

    fn login(&self) -> std::sync::MutexGuard<'_, Option<AbortHandle>> {
        self.login
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Stops sending and forgets the account, but not the client, to connect again without typing it.
    /// What is on Drive stays there.
    pub async fn disconnect(&self) -> Result<()> {
        let keys = load_keys().await;
        save_keys(Keys {
            refresh_token: String::new(),
            account: String::new(),
            ..keys.clone()
        })
        .await?;
        self.turn.fetch_add(1, Ordering::SeqCst);
        self.status.send_replace(Status::default());
        forget_record().await;
        if keys.is_connected()
            && let Err(error) = auth::revoke(&self.http, &self.endpoints, &keys).await
        {
            tracing::warn!("cannot revoke the access to Google Drive: {error}");
        }
        Ok(())
    }

    /// Sends the catalogue as it is now. When it is the same as the last one sent, only if `always`.
    /// Nothing happens while disconnected, nor with an empty catalogue: on a new computer, there is
    /// nothing in it to keep. Answers whether something was sent.
    pub async fn send(&self, api: &Api, always: bool) -> Result<bool> {
        let _one = self.sending.lock().await;
        let turn = self.turn.load(Ordering::SeqCst);
        let is_current = || self.turn.load(Ordering::SeqCst) == turn;
        let keys = load_keys().await;
        if !keys.is_connected() {
            return Ok(false);
        }
        let mut record = read_record().await;
        let before = record.clone();
        let outcome = self
            .send_with(&keys, api, always, &mut record, &is_current)
            .await;
        // The status is already that of another account, or of none.
        if !is_current() {
            return Ok(false);
        }
        record.failing_since = match outcome {
            Ok(()) => None,
            Err(_) => record.failing_since.or(Some(Utc::now())),
        };
        if record != before {
            write_record(&record).await;
        }
        self.status.send_modify(|status| {
            status.sending = false;
            status.progress = None;
            status.sent_at = record.sent_at;
            status.failing_since = record.failing_since;
            status.error = outcome.as_ref().err().cloned();
        });
        outcome.map(|()| record.sent_at != before.sent_at)
    }

    /// Writes in `record` what it sent, if there was anything to send.
    async fn send_with(
        &self,
        keys: &Keys,
        api: &Api,
        always: bool,
        record: &mut Record,
        is_current: &(dyn Fn() -> bool + Sync),
    ) -> Result<()> {
        let content = (api.clone().backup().await).map_err(|e| Error::Other(e.to_string()))?;
        if backup::is_empty(content.as_bytes()) {
            return Ok(());
        }
        let parcel = tokio::task::spawn_blocking(move || pack(&content))
            .await
            .map_err(|error| Error::Other(error.to_string()))?
            .map_err(|error| {
                Error::Other(format!("Não foi possível montar o backup: {error:#}"))
            })?;
        let print = fingerprint(&parcel.content);
        if !always && record.content == print {
            return Ok(());
        }
        self.status.send_modify(|status| status.sending = true);
        let token = auth::refresh(&self.http, &self.endpoints, keys).await?;
        self.deliver(&self.files(token), parcel, is_current).await?;
        record.sent_at = Some(Utc::now());
        record.content = print;
        Ok(())
    }

    /// The images go first, so that a copy on Drive always finds those it names.
    async fn deliver(
        &self,
        files: &Files<'_>,
        parcel: Parcel,
        is_current: &(dyn Fn() -> bool + Sync),
    ) -> Result<()> {
        let root = files.folder(ROOT, None).await?;
        for (folder, wanted) in [(GALLERY, parcel.images), (PICTURES, parcel.pictures)] {
            if wanted.is_empty() {
                continue;
            }
            let folder = files.folder(folder, Some(&root)).await?;
            let there = files.list(&folder).await?;
            let missing: Vec<_> = (wanted.into_iter())
                .filter(|(name, _)| !there.iter().any(|file| file.name == *name))
                .collect();
            let count = missing.len();
            for (index, (name, path)) in missing.into_iter().enumerate() {
                if !is_current() {
                    return Err(Error::Disconnected);
                }
                self.status
                    .send_modify(|status| status.progress = Some((index + 1, count)));
                match tokio::fs::read(&path).await {
                    Ok(bytes) => files.upload(&folder, None, &name, bytes).await?,
                    // It went while the others were sent; the catalogue is worth sending without it.
                    Err(error) => tracing::warn!("cannot read {}: {error}", path.display()),
                }
            }
        }
        if !is_current() {
            return Err(Error::Disconnected);
        }
        self.status.send_modify(|status| status.progress = None);
        let folder = files.folder(BACKUPS, Some(&root)).await?;
        let there = files.list(&folder).await?;
        let today = (there.iter()).find(|file| file.name == parcel.name);
        let id = today.map(|file| file.id.as_str());
        files
            .upload(&folder, id, &parcel.name, parcel.content.into_bytes())
            .await?;
        // The copy is made: one more that stays is no reason to say it failed.
        for old in surplus(&there, &parcel.name) {
            if let Err(error) = files.bin(old).await {
                tracing::warn!("cannot bin {} on Google Drive: {error}", old.name);
            }
        }
        Ok(())
    }

    /// The copies on Drive, of every computer, the latest first.
    pub async fn copies(&self) -> Result<Vec<Copy>> {
        self.copies_in(&self.access().await?).await
    }

    async fn copies_in(&self, files: &Files<'_>) -> Result<Vec<Copy>> {
        let Some(folder) = self.folder_of(files, BACKUPS).await? else {
            return Ok(Vec::new());
        };
        let mut copies: Vec<Copy> = (files.list(&folder).await?.into_iter())
            .filter_map(|file| {
                let device = named(&file.name)?.1.to_owned();
                Some(Copy { file, device })
            })
            .collect();
        copies.sort_by_key(|copy| std::cmp::Reverse(copy.made_at()));
        Ok(copies)
    }

    /// Brings `copy` back: its JSON, after the images it names that are not on this computer are in the
    /// gallery. They are kept by their content, so the catalogue sees nothing of it until the restore.
    pub async fn fetch(&self, copy: &Copy) -> Result<String> {
        let files = self.access().await?;
        let content = files.download(&copy.file, MAX_JSON_BYTES).await?;
        let content = String::from_utf8(content)
            .map_err(|_| Error::Other("Esse arquivo não é um backup do Uroboros.".into()))?;
        let gallery = gallery_of(&content)?;
        let images: Vec<GalleryImage> = gallery.into_iter().filter(album::is_missing).collect();
        if !images.is_empty()
            && let Some(folder) = self.folder_of(&files, GALLERY).await?
        {
            for file in files.list(&folder).await? {
                let Some(image) = images.iter().find(|image| image.file_name() == file.name) else {
                    continue;
                };
                let bytes = files.download(&file, album::MAX_BYTES).await?;
                // The catalogue is worth more than one image: it comes back without it, and says so.
                if let Err(error) = album::keep(image, &bytes) {
                    tracing::warn!("cannot keep an image of the backup: {error:#}");
                }
            }
        }
        if let Some(folder) = self.folder_of(&files, PICTURES).await? {
            for file in files.list(&folder).await? {
                if !album::is_picture(&file.name) || !content.contains(&file.name) {
                    continue;
                }
                let bytes = files.download(&file, album::MAX_BYTES).await?;
                if let Err(error) = album::keep_picture(&file.name, &bytes) {
                    tracing::warn!("cannot keep the picture of the backup: {error:#}");
                }
            }
        }
        Ok(content)
    }

    async fn folder_of(&self, files: &Files<'_>, name: &str) -> Result<Option<String>> {
        match files.find_folder(ROOT, None).await? {
            Some(root) => files.find_folder(name, Some(&root)).await,
            None => Ok(None),
        }
    }

    async fn access(&self) -> Result<Files<'_>> {
        let keys = load_keys().await;
        if !keys.is_connected() {
            return Err(Error::Disconnected);
        }
        let token = auth::refresh(&self.http, &self.endpoints, &keys).await;
        if let Err(Error::Expired) = token {
            self.status
                .send_modify(|status| status.error = Some(Error::Expired));
        }
        Ok(self.files(token?))
    }

    fn files(&self, token: String) -> Files<'_> {
        Files {
            http: &self.http,
            endpoints: &self.endpoints,
            token,
        }
    }
}

/// What changed that the user should hear of on any page: that they are in, or that the backup
/// stopped and only they can fix it.
pub fn notice(
    before: &Status,
    now: &Status,
    at: DateTime<Utc>,
) -> Option<std::result::Result<&'static str, &'static str>> {
    if before.connecting && !now.connecting && now.account.is_some() && now.error.is_none() {
        return Some(Ok("Google Drive conectado"));
    }
    let trouble = trouble(now, at)?;
    (self::trouble(before, at) != Some(trouble)).then_some(Err(match trouble {
        Trouble::Expired => {
            "O acesso ao Google Drive venceu. Conecte de novo em Configurações > Backup."
        }
        Trouble::Failing => {
            "O backup no Google Drive está falhando há dias. Veja em Configurações > Backup."
        }
    }))
}

/// What only the user can fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    Expired,
    /// For days: one or two without internet are nothing to interrupt anyone for.
    Failing,
}

pub fn trouble(status: &Status, at: DateTime<Utc>) -> Option<Trouble> {
    status.account.as_ref()?;
    match status.error.as_ref()? {
        Error::Expired => Some(Trouble::Expired),
        _ => (status.failing_since)
            .is_some_and(|since| at - since > LATE)
            .then_some(Trouble::Failing),
    }
}

/// The backup complete, and where what goes beside it is on this computer.
fn pack(content: &str) -> anyhow::Result<Parcel> {
    let config = Config::load();
    let content = backup::complete(content, &config)?;
    let mut images: Vec<_> = (gallery_of(&content)?.iter())
        .filter_map(|image| Some((image.file_name(), album::path(image).ok()?)))
        .filter(|(_, path)| path.is_file())
        .collect();
    // Two games may have the same image.
    images.sort();
    images.dedup();
    let pictures = (backup::pictures(&config).into_iter())
        .filter_map(|path| Some((path.file_name()?.to_str()?.to_owned(), path)))
        .filter(|(name, _)| album::is_picture(name))
        .collect();
    Ok(Parcel {
        name: file_name(Local::now().date_naive(), &device()),
        content,
        images,
        pictures,
    })
}

fn gallery_of(content: &str) -> Result<Vec<GalleryImage>> {
    #[derive(Deserialize)]
    struct Named {
        #[serde(default)]
        gallery: Vec<GalleryImage>,
    }
    serde_json::from_str::<Named>(content)
        .map(|named| named.gallery)
        .map_err(|_| Error::Other("Esse arquivo não é um backup do Uroboros.".into()))
}

/// Tells a backup from another by what matters in it: not when it was made, nor where the
/// windows were left.
fn fingerprint(content: &str) -> String {
    let mut backup: Value = serde_json::from_str(content).unwrap_or_default();
    if let Some(fields) = backup.as_object_mut() {
        fields.remove("created_at");
    }
    if let Some(desktop) = backup.get_mut("desktop").and_then(Value::as_object_mut) {
        desktop.remove("main_window");
        desktop.remove("friends_window");
    }
    (Sha256::digest(backup.to_string()).iter())
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn file_name(day: NaiveDate, device: &str) -> String {
    format!("{PREFIX}{}-{device}.json", day.format("%Y-%m-%d"))
}

/// The day and the computer a file of `backups/` is of. None when it is not one of ours.
fn named(name: &str) -> Option<(NaiveDate, &str)> {
    let stem = name.strip_prefix(PREFIX)?.strip_suffix(".json")?;
    let day = stem.get(..10)?.parse().ok()?;
    let device = stem.get(10..)?.strip_prefix('-')?;
    (!device.is_empty()).then_some((day, device))
}

/// What this computer is called, as a part of the name of a file.
fn device() -> String {
    device_named(&std::env::var("COMPUTERNAME").unwrap_or_default())
}

fn device_named(name: &str) -> String {
    let name: String = (name.chars())
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .take(40)
        .collect();
    match name.trim_matches('-') {
        "" => "computador".into(),
        name => name.into(),
    }
}

/// The oldest copies of the computer that just made `latest`, past the [`KEPT`] it keeps.
fn surplus<'a>(files: &'a [File], latest: &str) -> Vec<&'a File> {
    let Some((_, device)) = named(latest) else {
        return Vec::new();
    };
    let mut own: Vec<_> = (files.iter())
        .filter(|file| file.name != latest)
        .filter_map(|file| Some((named(&file.name)?, file)))
        .filter(|((_, of), _)| *of == device)
        .map(|((day, _), file)| (day, file))
        .collect();
    own.sort_by_key(|(day, _)| std::cmp::Reverse(*day));
    own.into_iter()
        .skip(KEPT - 1)
        .map(|(_, file)| file)
        .collect()
}

/// The answer, or what Google says went wrong.
async fn read(response: Response) -> Result<Response> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let body: Value = response.json().await.unwrap_or_default();
    Err(refusal(status, &body))
}

fn refusal(status: StatusCode, body: &Value) -> Error {
    let error = &body["error"];
    // The sign-in answers a word; Drive, an object with a list of reasons.
    let reason = (error.as_str())
        .or_else(|| error["errors"][0]["reason"].as_str())
        .unwrap_or_default();
    match reason {
        "invalid_grant" => return Error::Expired,
        "invalid_client" | "unauthorized_client" => return Error::WrongClient,
        "storageQuotaExceeded" => return Error::Full,
        "accessNotConfigured" | "SERVICE_DISABLED" => return Error::ApiOff,
        _ => {}
    }
    let said = (body["error_description"].as_str())
        .or_else(|| error["message"].as_str())
        .filter(|said| !said.is_empty());
    Error::Refused(said.map_or_else(|| status.to_string(), str::to_owned))
}

async fn load_keys() -> Keys {
    tokio::task::spawn_blocking(Keys::load)
        .await
        .unwrap_or_default()
}

async fn save_keys(keys: Keys) -> Result<()> {
    tokio::task::spawn_blocking(move || keys.save())
        .await
        .map_err(anyhow::Error::from)
        .and_then(|saved| saved)
        .map_err(|error| Error::Other(format!("Não foi possível guardar o acesso: {error:#}")))
}

fn record_file() -> Option<PathBuf> {
    Some(config::data_dir()?.join(RECORD_FILE))
}

async fn read_record() -> Record {
    let Some(path) = record_file() else {
        return Record::default();
    };
    let bytes = tokio::fs::read(path).await.unwrap_or_default();
    serde_json::from_slice(&bytes).unwrap_or_default()
}

/// Without it the same backup is sent again, and nothing worse.
async fn write_record(record: &Record) {
    let (Some(path), Ok(bytes)) = (record_file(), serde_json::to_vec(record)) else {
        return;
    };
    let written = tokio::task::spawn_blocking(move || config::write_whole(&path, &bytes)).await;
    if !matches!(written, Ok(Ok(()))) {
        tracing::warn!("cannot keep how the backup on Google Drive went");
    }
}

async fn forget_record() {
    if let Some(path) = record_file() {
        tokio::fs::remove_file(path).await.ok();
    }
}

#[cfg(test)]
mod tests;
