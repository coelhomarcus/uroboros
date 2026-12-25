//! Local settings. The keys and accounts of the integrations are kept in Windows Credential
//! Manager, not in the file.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use uroboros_backend::config::ProviderSettings;

const APP_DIR: &str = "Uroboros";
/// The folder of the app when it was called GameLog, taken over the first time it opens.
const LEGACY_DIR: &str = "GameLog";
const CONFIG_DIR_VAR: &str = "UROBOROS_CONFIG_DIR";
/// What the keys of the integrations are called in Credential Manager.
const PROVIDERS: &str = "providers";
/// The most a Windows credential holds.
const MAX_CREDENTIAL_BYTES: usize = 2560;

/// How every screen shows its games.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    #[default]
    Grid,
    List,
}

/// The colours of the app. Each is a palette of `theme.rs`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scheme {
    #[default]
    Carbon,
    Purple,
    Midnight,
    Ocean,
    Emerald,
    Crimson,
    Backloggd,
    Amber,
    Sakura,
    Neon,
    Handheld,
    Arctic,
    Oled,
}

impl Scheme {
    /// The grays first, then round the wheel of colours.
    pub const ALL: [Self; 13] = [
        Self::Carbon,
        Self::Oled,
        Self::Arctic,
        Self::Midnight,
        Self::Ocean,
        Self::Emerald,
        Self::Handheld,
        Self::Amber,
        Self::Crimson,
        Self::Backloggd,
        Self::Sakura,
        Self::Purple,
        Self::Neon,
    ];
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub layout: Layout,
    pub theme: Scheme,
    pub motion: crate::motion::Mode,
    /// Only the logo in the title bar, without the name of the app.
    pub hide_app_name: bool,
    /// Where the main window was left. This and the next are of the screens of this computer.
    pub main_window: Option<crate::place::Place>,
    /// Where the window of the friends was left: its corner, width and height.
    pub friends_window: Option<[f32; 4]>,
    /// Do not look for new versions of the app.
    pub manual_updates: bool,
    /// Do not tell when a wish goes on sale or comes out.
    pub quiet_wishes: bool,
    /// Do not tell when an episode airs or an anime the user watched is continued.
    pub quiet_anime: bool,
    /// Show covers their source flagged as sexual or violent.
    pub show_explicit_covers: bool,
    /// The page of a game in the colours of the theme only, without those of its art.
    pub plain_game_pages: bool,
    /// Download the optional index and show physical editions on game pages.
    pub show_3d_boxes: bool,
    /// Games the user said are not the same, though they look it, each group by its sorted ids.
    pub distinct_games: Vec<Vec<i64>>,
    /// Who uses the app. One for now: see [`crate::profile`].
    pub profiles: Vec<crate::profile::Profile>,
}

impl Config {
    /// A missing or damaged file falls back to the defaults, which open the setup screen.
    pub fn load() -> Self {
        config_dir()
            .and_then(|dir| Ok(fs::read_to_string(dir.join("config.json"))?))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let dir = config_dir()?;
        fs::create_dir_all(&dir)?;
        write_whole(
            &dir.join("config.json"),
            serde_json::to_string_pretty(self)?.as_bytes(),
        )?;
        Ok(())
    }
}

/// Writes a file whole or not at all: closed in the middle, the app would leave half of it where a
/// good one was.
pub fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    let partial = partial(path);
    let written = fs::write(&partial, bytes).and_then(|()| fs::rename(&partial, path));
    if written.is_err() {
        fs::remove_file(&partial).ok();
    }
    Ok(written?)
}

/// Where a file is written before it takes the place of `path`, in the same folder.
pub fn partial(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".tmp");
    name.into()
}

/// The keys and accounts of the integrations. Missing or unreadable, every one is off.
pub fn load_providers() -> ProviderSettings {
    load_secret(PROVIDERS)
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn save_providers(settings: &ProviderSettings) -> Result<()> {
    // An old account must not appear on the next launch after switching users.
    let previous = load_providers();
    save_secret(PROVIDERS, &serde_json::to_vec(settings)?)?;
    if (previous.steam.steam_id != settings.steam.steam_id
        || previous.steam.api_key != settings.steam.api_key
        || previous.playstation.npsso != settings.playstation.npsso
        || previous.vndb.user != settings.vndb.user)
        && let Err(error) = crate::profile::cache_accounts(&[])
    {
        tracing::warn!("cannot clear cached account profiles: {error:#}");
    }
    Ok(())
}

/// What is kept under `name` in Windows Credential Manager, or in a file of that name in the folder
/// tests chose.
pub fn load_secret(name: &str) -> Option<Vec<u8>> {
    if is_overridden() {
        return fs::read(secret_file(name).ok()?).ok();
    }
    credential(name).ok()?.get_secret().ok()
}

pub fn save_secret(name: &str, bytes: &[u8]) -> Result<()> {
    if is_overridden() {
        let path = secret_file(name)?;
        fs::create_dir_all(config_dir()?)?;
        return write_whole(&path, bytes);
    }
    if bytes.len() > MAX_CREDENTIAL_BYTES {
        bail!("the keys are too long to keep in Credential Manager");
    }
    credential(name)?
        .set_secret(bytes)
        .context("cannot write to Windows Credential Manager")
}

fn secret_file(name: &str) -> Result<PathBuf> {
    Ok(config_dir()?.join(format!("{name}.json")))
}

/// The catalogue: games, playthroughs and accounts.
pub fn database_path() -> Result<PathBuf> {
    Ok(config_dir()?.join(DATABASE))
}

/// The copies of the catalogue the app makes by itself.
pub fn backup_dir() -> Result<PathBuf> {
    Ok(config_dir()?.join("backups"))
}

/// What went wrong, a file a day. See [`crate::log`].
pub fn log_dir() -> Result<PathBuf> {
    Ok(config_dir()?.join("logs"))
}

/// The user's own images of their games, each named by its content. See [`crate::album`].
pub fn gallery_dir() -> Result<PathBuf> {
    Ok(config_dir()?.join("gallery"))
}

pub fn image_cache_dir() -> Option<PathBuf> {
    let base = match env::var_os(CONFIG_DIR_VAR) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env::var_os("LOCALAPPDATA")?).join(APP_DIR),
    };
    Some(base.join("images"))
}

fn credential(name: &str) -> Result<keyring::Entry> {
    Ok(keyring::Entry::new(APP_DIR, name)?)
}

/// Tests point the app at a scratch directory and must not touch the real credentials.
pub fn is_overridden() -> bool {
    env::var_os(CONFIG_DIR_VAR).is_some()
}

/// Where the app keeps its own files, beside the config.
pub fn data_dir() -> Option<PathBuf> {
    config_dir().ok()
}

/// Brings over what the app kept as GameLog, beside the covers. Only while the new folders do not
/// exist, so it happens once; whatever cannot be moved stays, and the app starts without it.
pub fn adopt_legacy_folders() {
    if is_overridden() {
        return;
    }
    for var in ["APPDATA", "LOCALAPPDATA"] {
        let Some(base) = env::var_os(var).map(PathBuf::from) else {
            continue;
        };
        let (old, new) = (base.join(LEGACY_DIR), base.join(APP_DIR));
        if old.is_dir() && !new.exists() {
            fs::rename(&old, &new).ok();
        }
    }
}

/// Brings what the app kept in `%APPDATA%` beside its images in `%LOCALAPPDATA%`, so that all of
/// it is in one folder. Once, while that folder has no catalogue. The catalogue goes first: when it
/// cannot, as when an older Uroboros still has it open, nothing moves and the app reads it where it
/// is. What a file of the config says about the old folder, such as the picture of the profile,
/// follows it.
pub fn adopt_roaming_folder() {
    if is_overridden() {
        return;
    }
    let (Some(roaming), Some(local)) = (env::var_os("APPDATA"), env::var_os("LOCALAPPDATA")) else {
        return;
    };
    let (old, new) = (
        PathBuf::from(roaming).join(APP_DIR),
        PathBuf::from(local).join(APP_DIR),
    );
    if !old.is_dir() || new.join(DATABASE).exists() || fs::create_dir_all(&new).is_err() {
        return;
    }
    if let Err(error) = move_into(&old, &new) {
        tracing::warn!("cannot bring the folder of the app over: {error:#}");
    }
}

const DATABASE: &str = "uroboros.db";

fn move_into(old: &Path, new: &Path) -> Result<()> {
    // SQLite keeps what is not in the file yet beside it: the three go together or none does.
    let database = [DATABASE, "uroboros.db-wal", "uroboros.db-shm"];
    let mut moved = Vec::new();
    for name in database {
        if !old.join(name).exists() {
            continue;
        }
        if let Err(error) = fs::rename(old.join(name), new.join(name)) {
            for name in moved {
                fs::rename(new.join(name), old.join(name)).ok();
            }
            return Err(error).context("the catalogue is in use");
        }
        moved.push(name);
    }
    for entry in fs::read_dir(old)?.flatten() {
        let target = new.join(entry.file_name());
        if !target.exists() {
            fs::rename(entry.path(), &target).ok();
        }
    }
    let config = new.join("config.json");
    if let Ok(text) = fs::read_to_string(&config) {
        let quoted = |path: &Path| serde_json::to_string(&path.display().to_string());
        if let (Ok(from), Ok(to)) = (quoted(old), quoted(new)) {
            let (from, to) = (from.trim_matches('"'), to.trim_matches('"'));
            if text.contains(from) {
                fs::write(&config, text.replace(from, to))?;
            }
        }
    }
    // Only goes when everything left it.
    fs::remove_dir(old).ok();
    Ok(())
}

fn config_dir() -> Result<PathBuf> {
    if let Some(dir) = env::var_os(CONFIG_DIR_VAR) {
        return Ok(dir.into());
    }
    let local = env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?;
    let local = PathBuf::from(local).join(APP_DIR);
    // Until the catalogue could be brought over, it is read where it was.
    let roaming = env::var_os("APPDATA").map(|base| PathBuf::from(base).join(APP_DIR));
    match roaming {
        Some(roaming) if roaming.join(DATABASE).exists() && !local.join(DATABASE).exists() => {
            Ok(roaming)
        }
        _ => Ok(local),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_config_of_the_launcher_it_once_was() {
        let config: Config = serde_json::from_str(
            r#"{ "theme": "purple", "tabs_off": ["store"], "quit_on_close": true,
                 "launches": { "7": "C:\\Jogos\\gta.exe" }, "hidden_from_library": [{ "jast": 79 }] }"#,
        )
        .unwrap();
        assert_eq!(config.theme, Scheme::Purple);
        assert!(!config.show_3d_boxes);
    }

    #[test]
    fn a_file_is_replaced_whole_and_one_that_fails_leaves_nothing() {
        let dir = std::env::temp_dir().join(format!("uroboros-whole-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("copy.json");
        write_whole(&path, b"old").unwrap();
        write_whole(&path, b"new").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        // A folder cannot be replaced by a file: what was written on the way goes.
        fs::create_dir_all(dir.join("folder/inside")).unwrap();
        assert!(write_whole(&dir.join("folder"), b"x").is_err());
        assert!(!partial(&path).exists() && !partial(&dir.join("folder")).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn remembers_motion_and_defaults_old_files_to_system() {
        use crate::motion::Mode;
        assert_eq!(
            serde_json::from_str::<Config>("{}").unwrap().motion,
            Mode::Auto
        );
        for motion in Mode::ALL {
            let saved = serde_json::to_string(&Config {
                motion,
                ..Config::default()
            })
            .unwrap();
            assert_eq!(
                serde_json::from_str::<Config>(&saved).unwrap().motion,
                motion
            );
        }
    }

    #[test]
    fn boxes_are_opt_in_and_remembered() {
        assert!(!Config::default().show_3d_boxes);
        for enabled in [true, false] {
            let config = Config {
                show_3d_boxes: enabled,
                ..Config::default()
            };
            let saved = serde_json::to_string(&config).unwrap();
            assert_eq!(
                serde_json::from_str::<Config>(&saved)
                    .unwrap()
                    .show_3d_boxes,
                enabled
            );
        }
    }

    #[test]
    fn the_folder_comes_over_whole_and_the_config_follows_it() {
        let root = env::temp_dir().join(format!("uroboros-move-{}", std::process::id()));
        let (old, new) = (root.join("Roaming"), root.join("Local"));
        fs::create_dir_all(old.join("backups")).unwrap();
        fs::create_dir_all(new.join("images")).unwrap();
        fs::write(old.join(DATABASE), "db").unwrap();
        fs::write(old.join("uroboros.db-wal"), "wal").unwrap();
        let picture = old.join("profile").join("me.png");
        let config = serde_json::json!({ "picture": picture }).to_string();
        fs::write(old.join("config.json"), config).unwrap();
        move_into(&old, &new).unwrap();
        assert!(!old.exists());
        assert_eq!(
            fs::read_to_string(new.join("uroboros.db-wal")).unwrap(),
            "wal"
        );
        assert!(new.join("backups").is_dir() && new.join("images").is_dir());
        let config: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(new.join("config.json")).unwrap()).unwrap();
        assert_eq!(
            config["picture"].as_str(),
            Some(new.join("profile").join("me.png").to_str().unwrap())
        );
        fs::remove_dir_all(root).ok();
    }
}
