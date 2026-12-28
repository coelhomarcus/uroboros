//! Domain types and API payloads shared by the server and the desktop app.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Where a game stands in the backlog.
///
/// There is deliberately no `Finished` variant: finishing a game is recorded by hand as a
/// [`FinishedEntry`], never derived from a status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameStatus {
    Playing,
    /// Played on and on, with no end to reach: a multiplayer, a sandbox, a game of seasons.
    Ongoing,
    Backlog,
    Wishlist,
    Paused,
    Dropped,
}

impl GameStatus {
    pub const ALL: [Self; 6] = [
        Self::Playing,
        Self::Ongoing,
        Self::Backlog,
        Self::Wishlist,
        Self::Paused,
        Self::Dropped,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Playing => "playing",
            Self::Ongoing => "ongoing",
            Self::Backlog => "backlog",
            Self::Wishlist => "wishlist",
            Self::Paused => "paused",
            Self::Dropped => "dropped",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == value)
    }
}

/// The editable part of a game. Updates replace every field.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameInput {
    pub title: String,
    pub status: Option<GameStatus>,
    pub platform: Option<String>,
    pub started_on: Option<NaiveDate>,
    pub notes: String,
    pub cover_url: Option<String>,
    /// The cover was flagged as sexual or violent by its source.
    pub cover_explicit: bool,
    pub hero_url: Option<String>,
    /// The logo the user chose. Without one, the page looks for it ([`PageArt`]).
    pub logo_url: Option<String>,
    pub logo_place: Option<LogoPlace>,
    /// The box the user chose. Without one, it is the first of those found.
    pub box_art: Option<BoxArt>,
    /// How the user has the game. `None` when they did not say. Missing from backups older than
    /// version 5.
    pub medium: Option<Medium>,
    pub summary: Option<String>,
    pub release_date: Option<NaiveDate>,
    pub developer: Option<String>,
    pub genres: Vec<String>,
    pub igdb_id: Option<i64>,
    pub vndb_id: Option<String>,
    pub steam_app_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Game {
    pub id: i64,
    #[serde(flatten)]
    pub data: GameInput,
    /// Filled by the server on request, never by the user, so it is not part of [`GameInput`].
    #[serde(default)]
    pub time_to_beat: Option<TimeToBeat>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeSource {
    Igdb,
    Howlongtobeat,
}

/// How long players take to finish a game, in seconds. A time nobody reported stays empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimeToBeat {
    pub source: TimeSource,
    /// The id of the game at the source.
    pub external_id: String,
    /// The story alone.
    pub main: Option<u32>,
    /// The story and some side content.
    pub extra: Option<u32>,
    /// Everything.
    pub complete: Option<u32>,
    /// How many players the averages come from, when the source says.
    pub submissions: Option<u32>,
    pub fetched_at: DateTime<Utc>,
}

impl TimeToBeat {
    pub fn is_empty(&self) -> bool {
        self.main.is_none() && self.extra.is_none() && self.complete.is_none()
    }
}

/// The editable part of one completed playthrough.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FinishedInput {
    pub game_id: i64,
    pub started_on: Option<NaiveDate>,
    pub finished_on: Option<NaiveDate>,
    /// The version of the game.
    pub platform: Option<String>,
    /// What it was played on, which an emulator makes another one. `None` when the user did not say.
    pub played_on: Option<String>,
    pub notes: String,
    /// 1 to 10.
    pub rating: Option<u8>,
    /// How far it went. `None` when the user did not say. Missing from backups older than version 5.
    pub completion: Option<Completion>,
}

/// How the user has a game: on a disc or cartridge, bought in a store, while a subscription lasts or
/// lent by someone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Medium {
    Physical,
    Digital,
    Subscription,
    Borrowed,
}

impl Medium {
    pub const ALL: [Self; 4] = [
        Self::Physical,
        Self::Digital,
        Self::Subscription,
        Self::Borrowed,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Physical => "physical",
            Self::Digital => "digital",
            Self::Subscription => "subscription",
            Self::Borrowed => "borrowed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.as_str() == value)
    }
}

/// How far a playthrough went: the story, more than it, or everything there was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Completion {
    /// The story to its end.
    Story,
    /// The story and part of the rest.
    Extras,
    /// Everything: 100%, every achievement or the platinum.
    Full,
}

impl Completion {
    pub const ALL: [Self; 3] = [Self::Story, Self::Extras, Self::Full];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Story => "story",
            Self::Extras => "extras",
            Self::Full => "full",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_str() == value)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinishedEntry {
    pub id: i64,
    #[serde(flatten)]
    pub data: FinishedInput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Steam,
    Playstation,
    Vndb,
}

impl Platform {
    pub const ALL: [Self; 3] = [Self::Steam, Self::Playstation, Self::Vndb];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Steam => "steam",
            Self::Playstation => "playstation",
            Self::Vndb => "vndb",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == value)
    }
}

/// The list of the account a game is in.
///
/// `Finished` is what VNDB says. It only helps the user fill in a [`FinishedEntry`]; nothing
/// turns one into the other without them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountList {
    /// Owned or played, with nothing more specific known.
    #[default]
    Library,
    Playing,
    Finished,
    Paused,
    Dropped,
    Wishlist,
}

impl AccountList {
    pub const ALL: [Self; 6] = [
        Self::Library,
        Self::Playing,
        Self::Finished,
        Self::Paused,
        Self::Dropped,
        Self::Wishlist,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Library => "library",
            Self::Playing => "playing",
            Self::Finished => "finished",
            Self::Paused => "paused",
            Self::Dropped => "dropped",
            Self::Wishlist => "wishlist",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|list| list.as_str() == value)
    }
}

/// A game reported by an account: Steam, PlayStation or VNDB. It is not part of the
/// catalogue until the user adds it, at which point `game_id` points to the catalogue entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlatformGame {
    pub platform: Platform,
    pub external_id: String,
    pub name: String,
    pub list: AccountList,
    /// What its store shows it with: a banner on Steam, the only art there is elsewhere.
    pub image_url: Option<String>,
    /// The box art, where the account has it apart from the image.
    #[serde(default)]
    pub cover_url: Option<String>,
    /// The image was flagged as sexual or violent by its source.
    pub image_explicit: bool,
    pub playtime_minutes: i64,
    pub last_played_at: Option<DateTime<Utc>>,
    /// Trophy completion percentage.
    pub trophy_progress: Option<u8>,
    /// Console generation, such as "PS5".
    pub system: Option<String>,
    /// When it entered the list.
    pub added_at: Option<DateTime<Utc>>,
    pub started_on: Option<NaiveDate>,
    pub finished_on: Option<NaiveDate>,
    /// 1 to 10.
    pub rating: Option<u8>,
    /// Other names of the game, to recognise it in the catalogue.
    #[serde(default)]
    pub alternative_titles: Vec<String>,
    pub game_id: Option<i64>,
    /// The playthrough in "Zerados" this stands for, as told by the user.
    #[serde(default)]
    pub finished_id: Option<i64>,
    /// The user undid the link, so syncs leave it alone.
    #[serde(default)]
    pub unlinked: bool,
    /// The user does not want to see it in the account.
    #[serde(default)]
    pub hidden: bool,
    /// Lent by another member of the Steam family, not owned.
    #[serde(default)]
    pub shared: bool,
    /// The PlayStation trophy list of the game (`npCommunicationId`).
    #[serde(default)]
    pub trophy_id: Option<String>,
    /// When the store says the game comes out. Only some stores say, and only for some lists.
    #[serde(default)]
    pub release: Option<Release>,
    /// What the user chose to see in place of the images above.
    #[serde(default)]
    pub artwork: ChosenArtwork,
}

/// How much of a release date a store gives.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DatePrecision {
    #[default]
    Day,
    Month,
    Quarter,
    Year,
}

/// When a game comes out, as precisely as its store says and no more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    /// The first day of the period the store gives. `None` when the store says only that the
    /// game is coming.
    pub date: Option<NaiveDate>,
    #[serde(default)]
    pub precision: DatePrecision,
}

impl Release {
    pub fn on(date: NaiveDate) -> Self {
        Self {
            date: Some(date),
            precision: DatePrecision::Day,
        }
    }

    /// Announced, with no date.
    pub fn coming() -> Self {
        Self {
            date: None,
            precision: DatePrecision::Day,
        }
    }

    /// A date of the period, made into the first day of it.
    pub fn within(date: NaiveDate, precision: DatePrecision) -> Self {
        use chrono::Datelike as _;
        let month = match precision {
            DatePrecision::Day | DatePrecision::Month => date.month(),
            DatePrecision::Quarter => (date.month0() / 3) * 3 + 1,
            DatePrecision::Year => 1,
        };
        let day = if precision == DatePrecision::Day {
            date.day()
        } else {
            1
        };
        Self {
            date: NaiveDate::from_ymd_opt(date.year(), month, day),
            precision,
        }
    }

    /// The last day of the period, when there is one.
    pub fn last_day(&self) -> Option<NaiveDate> {
        let date = self.date?;
        let months = match self.precision {
            DatePrecision::Day => return Some(date),
            DatePrecision::Month => 1,
            DatePrecision::Quarter => 3,
            DatePrecision::Year => 12,
        };
        date.checked_add_months(chrono::Months::new(months))?
            .pred_opt()
    }

    /// Not out yet as of `today`: announced without a date, or due today or later. A game due
    /// some time in a period counts as coming until the period ends.
    pub fn is_upcoming(&self, today: NaiveDate) -> bool {
        self.last_day().is_none_or(|last| last >= today)
    }
}

impl PlatformGame {
    pub fn new(platform: Platform, external_id: String, name: String) -> Self {
        Self {
            platform,
            external_id,
            name,
            list: AccountList::default(),
            image_url: None,
            cover_url: None,
            image_explicit: false,
            playtime_minutes: 0,
            last_played_at: None,
            trophy_progress: None,
            system: None,
            added_at: None,
            started_on: None,
            finished_on: None,
            rating: None,
            alternative_titles: vec![],
            game_id: None,
            finished_id: None,
            unlinked: false,
            hidden: false,
            shared: false,
            trophy_id: None,
            release: None,
            artwork: ChosenArtwork::default(),
        }
    }

    /// What to show where a cover goes.
    pub fn cover(&self) -> Option<&str> {
        (self.artwork.cover_url.as_deref())
            .or(self.cover_url.as_deref())
            .or(self.image_url.as_deref())
    }

    /// Whether [`Self::cover`] is flagged as sexual or violent.
    pub fn cover_explicit(&self) -> bool {
        match self.artwork.cover_url {
            Some(_) => self.artwork.cover_explicit,
            None => self.image_explicit,
        }
    }
}

/// Images the user gave an account game. Once it is in the catalogue, those of its [`Game`] count.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChosenArtwork {
    pub cover_url: Option<String>,
    #[serde(default)]
    pub cover_explicit: bool,
    pub hero_url: Option<String>,
    #[serde(default)]
    pub logo_url: Option<String>,
    #[serde(default)]
    pub logo_place: Option<LogoPlace>,
}

impl ChosenArtwork {
    pub fn is_empty(&self) -> bool {
        self.cover_url.is_none()
            && self.hero_url.is_none()
            && self.logo_url.is_none()
            && self.logo_place.is_none()
    }
}

/// Where on the banner the logo of a game is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogoPosition {
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    /// Where Steam puts those nobody moved.
    #[default]
    BottomLeft,
    Bottom,
    BottomRight,
}

impl LogoPosition {
    /// Row by row, as they are on the banner.
    pub const ALL: [Self; 9] = [
        Self::TopLeft,
        Self::Top,
        Self::TopRight,
        Self::Left,
        Self::Center,
        Self::Right,
        Self::BottomLeft,
        Self::Bottom,
        Self::BottomRight,
    ];
}

/// How the user placed a logo over its banner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogoPlace {
    pub position: LogoPosition,
    /// In percent of the usual size.
    pub size: u8,
}

impl LogoPlace {
    pub const SIZES: std::ops::RangeInclusive<u8> = 50..=200;
}

impl Default for LogoPlace {
    fn default() -> Self {
        Self {
            position: LogoPosition::default(),
            size: 100,
        }
    }
}

/// What the top of the page of a game is drawn with when the user chose nothing: the art Steam made
/// for its library, or what SteamGridDB has.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageArt {
    pub logo_url: Option<String>,
    pub hero_url: Option<String>,
}

/// One side of the box a game was sold in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoxImage {
    pub url: String,
    #[serde(default)]
    pub explicit: bool,
}

/// A box a game was sold in, as scanned: all of one release, so that the sides belong together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoxArt {
    pub front: BoxImage,
    /// Many were scanned without one.
    pub spine: Option<BoxImage>,
    /// `None` while nobody has sent more than its front, as happens with new games.
    pub back: Option<BoxImage>,
    /// What it was sold for, as a game has it in `platform`.
    #[serde(default)]
    pub system: Option<String>,
    /// Where it was sold, in the words of who has the images.
    #[serde(default)]
    pub region: Option<String>,
    /// The label of the disc that came in it, as photographed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disc: Option<BoxImage>,
    /// The front and the back of the cartridge or the card that came in it, as photographed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cart_front: Option<BoxImage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cart_back: Option<BoxImage>,
}

impl BoxArt {
    /// Whether both are the same box, however much of it each knows: one chosen before the disc and
    /// the cartridge were read is still the box found now.
    pub fn is_same_box(&self, other: &Self) -> bool {
        self.front.url == other.front.url
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewsKind {
    /// A fix or a patch, which comes without a picture.
    SmallUpdate,
    Update,
    MajorUpdate,
    Event,
    News,
}

/// Something the developer of a Steam game announced.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewsItem {
    pub kind: NewsKind,
    pub title: String,
    pub published_at: DateTime<Utc>,
    /// How it begins, in plain text.
    pub summary: Option<String>,
    pub image_url: Option<String>,
    /// Its page in the store.
    pub url: String,
}

/// Gives an account game its images. Without any, it goes back to those of its store. In a backup,
/// it may name a game that is no longer in the account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccountArtwork {
    pub platform: Platform,
    pub external_id: String,
    #[serde(flatten)]
    pub artwork: ChosenArtwork,
}

/// Hides an account game from its account, or shows it again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HidePlatformGame {
    pub platform: Platform,
    pub external_id: String,
    pub hidden: bool,
}

/// Adds a platform game to the catalogue, or links it to a game that is already there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AddPlatformGame {
    pub platform: Platform,
    pub external_id: String,
    /// Link to this game instead of creating one.
    pub game_id: Option<i64>,
    pub status: Option<GameStatus>,
}

/// Says which game of the catalogue, and which playthrough, an account game is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinkPlatformGame {
    pub platform: Platform,
    pub external_id: String,
    /// `None` undoes the link.
    pub game_id: Option<i64>,
    pub finished_id: Option<i64>,
}

/// Where an anime stands.
///
/// As with [`GameStatus`], there is no `Watched` variant: watching one to its end is recorded by hand
/// as a [`WatchEntry`], never derived from a status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimeStatus {
    Watching,
    /// Meant to be watched one day: the wishes of the anime, which cost nothing.
    Planning,
    Paused,
    Dropped,
}

impl AnimeStatus {
    pub const ALL: [Self; 4] = [Self::Watching, Self::Planning, Self::Paused, Self::Dropped];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Watching => "watching",
            Self::Planning => "planning",
            Self::Paused => "paused",
            Self::Dropped => "dropped",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == value)
    }
}

/// What an anime is, as AniList tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimeFormat {
    Tv,
    /// Episodes of a few minutes.
    TvShort,
    Movie,
    Special,
    Ova,
    Ona,
    /// A music video.
    Music,
}

impl AnimeFormat {
    pub const ALL: [Self; 7] = [
        Self::Tv,
        Self::TvShort,
        Self::Movie,
        Self::Special,
        Self::Ova,
        Self::Ona,
        Self::Music,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tv => "tv",
            Self::TvShort => "tv_short",
            Self::Movie => "movie",
            Self::Special => "special",
            Self::Ova => "ova",
            Self::Ona => "ona",
            Self::Music => "music",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.as_str() == value)
    }
}

/// The season of the year an anime started airing in, as the Japanese schedule names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimeSeason {
    Winter,
    Spring,
    Summer,
    Fall,
}

impl AnimeSeason {
    pub const ALL: [Self; 4] = [Self::Winter, Self::Spring, Self::Summer, Self::Fall];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Winter => "winter",
            Self::Spring => "spring",
            Self::Summer => "summer",
            Self::Fall => "fall",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == value)
    }
}

/// The editable part of an anime: one season or film, as AniList counts them. Updates replace every
/// field.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AnimeInput {
    pub title: String,
    #[serde(default)]
    pub title_romaji: Option<String>,
    #[serde(default)]
    pub title_native: Option<String>,
    #[serde(default)]
    pub status: Option<AnimeStatus>,
    #[serde(default)]
    pub format: Option<AnimeFormat>,
    /// How many there are. `None` while nobody knows, as for one still airing.
    #[serde(default)]
    pub episodes: Option<u32>,
    /// How many the user watched this time, counted by hand.
    #[serde(default)]
    pub progress: u32,
    #[serde(default)]
    pub started_on: Option<NaiveDate>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub cover_explicit: bool,
    #[serde(default)]
    pub banner_url: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub season: Option<AnimeSeason>,
    #[serde(default)]
    pub season_year: Option<i32>,
    /// When its first episode aired.
    #[serde(default)]
    pub aired_on: Option<NaiveDate>,
    #[serde(default)]
    pub studio: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub anilist_id: Option<i64>,
    #[serde(default)]
    pub mal_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anime {
    pub id: i64,
    #[serde(flatten)]
    pub data: AnimeInput,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// One time an anime was watched to its end. Recorded only by the user.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WatchInput {
    pub anime_id: i64,
    #[serde(default)]
    pub started_on: Option<NaiveDate>,
    #[serde(default)]
    pub finished_on: Option<NaiveDate>,
    #[serde(default)]
    pub notes: String,
    /// 1 to 10, half stars.
    #[serde(default)]
    pub rating: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WatchEntry {
    pub id: i64,
    #[serde(flatten)]
    pub data: WatchInput,
}

/// An anime, a manga, a comic, a film or a series, where something is the same for all but for which
/// one it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Anime,
    Manga,
    Comic,
    Film,
    /// With all its seasons.
    Series,
}

impl MediaKind {
    /// As the routes and the sites name them.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Anime => "anime",
            Self::Manga => "manga",
            Self::Comic => "comic",
            Self::Film => "film",
            Self::Series => "series",
        }
    }
}

/// Where a picture of an anime, a manga or a comic comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaArtSource {
    Anilist,
    Mal,
    Kitsu,
    ComicVine,
    Tmdb,
}

/// A cover or a banner one of the sites has for an anime or a manga.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaPicture {
    pub url: String,
    pub source: MediaArtSource,
}

/// The covers and banners to choose from for an anime or a manga, the most faithful first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaArt {
    pub covers: Vec<MediaPicture>,
    pub banners: Vec<MediaPicture>,
}

/// How many covers of AniList a switch to those of MyAnimeList looked at, and how many it changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoversSwitched {
    pub checked: usize,
    pub changed: usize,
}

/// Where what describes an anime, a manga or a comic came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaSource {
    #[default]
    Anilist,
    /// MyAnimeList, by its official API.
    Mal,
    /// Comic Vine, of the comics alone, which are nowhere else.
    ComicVine,
    /// The Movie Database, of the films and the series alone.
    Tmdb,
}

impl MediaSource {
    pub const ALL: [Self; 4] = [Self::Mal, Self::Anilist, Self::ComicVine, Self::Tmdb];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Anilist => "anilist",
            Self::Mal => "mal",
            Self::ComicVine => "comic_vine",
            Self::Tmdb => "tmdb",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|source| source.as_str() == value)
    }
}

/// How MyAnimeList rates an anime or a manga now. Read when its page opens, never kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct MalStats {
    /// The average score, 1 to 10.
    pub mean: Option<f32>,
    /// By score, the best first.
    pub rank: Option<u32>,
    /// By members, the most first.
    pub popularity: Option<u32>,
    /// How many have it on their list.
    pub members: Option<u32>,
}

/// What is coming of an anime of the catalogue, as AniList says it now. Never saved: it changes every
/// week.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimeOutlook {
    /// Of the catalogue.
    pub anime_id: i64,
    /// How many episodes aired when it was asked. `None` when AniList does not know.
    pub aired: Option<u32>,
    pub next_episode: Option<NextEpisode>,
    /// What goes on from it, the first to come out first.
    pub sequels: Vec<Sequel>,
}

impl AnimeOutlook {
    /// How many episodes aired by `now`, which may be after the next one did.
    pub fn aired_by(&self, now: DateTime<Utc>) -> Option<u32> {
        match self.next_episode {
            Some(next) if next.airs_at <= now => Some(next.number),
            _ => self.aired,
        }
    }

    /// The next episode, unless it aired since AniList was asked.
    pub fn coming(&self, now: DateTime<Utc>) -> Option<NextEpisode> {
        self.next_episode.filter(|next| next.airs_at > now)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextEpisode {
    pub number: u32,
    pub airs_at: DateTime<Utc>,
}

/// An anime that goes on from another: its next season, or the film after it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sequel {
    pub anilist_id: i64,
    pub mal_id: Option<i64>,
    pub title: String,
    pub format: Option<AnimeFormat>,
    pub stage: MediaStage,
    /// When it began, or will.
    pub starts: Option<Release>,
    pub cover_url: Option<String>,
    #[serde(default)]
    pub cover_explicit: bool,
}

/// What an anime or a manga is to the one whose page shows it, in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    /// What it was made from.
    Source,
    /// What was made from it.
    Adaptation,
    Prequel,
    Sequel,
    /// The main story, of which it is a part.
    Parent,
    SideStory,
    SpinOff,
    Alternative,
    Summary,
    Compilation,
    Contains,
    /// Only a character in common.
    Character,
    Other,
}

/// An anime or a manga tied to one of the catalogue, as AniList says it now. Never saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelatedWork {
    pub relation: Relation,
    pub anilist_id: i64,
    pub mal_id: Option<i64>,
    pub title: String,
    pub work: WorkFormat,
    /// Where a manga is from, as in [`MangaInput`]: "KR" makes it a manhwa.
    pub country: Option<String>,
    /// `None` for one cancelled.
    pub stage: Option<MediaStage>,
    /// When it began, or will.
    pub starts: Option<Release>,
    pub cover_url: Option<String>,
    #[serde(default)]
    pub cover_explicit: bool,
}

/// Which of the two a work is, and what it is among them when AniList says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "format", rename_all = "snake_case")]
pub enum WorkFormat {
    Anime(Option<AnimeFormat>),
    Manga(Option<MangaFormat>),
}

impl WorkFormat {
    pub fn kind(self) -> MediaKind {
        match self {
            Self::Anime(_) => MediaKind::Anime,
            Self::Manga(_) => MediaKind::Manga,
        }
    }
}

/// How far an anime or a manga is, for everyone and not for the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaStage {
    /// Not out yet.
    Announced,
    Airing,
    Finished,
}

/// An anime as AniList or MyAnimeList describes it, to add or to bring up to date. Nothing of it is
/// saved until the user adds it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AnimeResult {
    #[serde(default)]
    pub source: MediaSource,
    pub anilist_id: Option<i64>,
    pub mal_id: Option<i64>,
    /// The English title when there is one, else the romaji.
    pub title: String,
    pub title_romaji: Option<String>,
    pub title_native: Option<String>,
    pub format: Option<AnimeFormat>,
    pub episodes: Option<u32>,
    pub season: Option<AnimeSeason>,
    pub season_year: Option<i32>,
    pub aired_on: Option<NaiveDate>,
    pub studio: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    pub summary: Option<String>,
    pub cover_url: Option<String>,
    /// AniList marks it as for adults.
    #[serde(default)]
    pub cover_explicit: bool,
    pub banner_url: Option<String>,
}

impl AnimeResult {
    /// What adding it saves, before the user says where it stands.
    pub fn input(&self) -> AnimeInput {
        AnimeInput {
            title: self.title.clone(),
            title_romaji: self.title_romaji.clone(),
            title_native: self.title_native.clone(),
            format: self.format,
            episodes: self.episodes,
            cover_url: self.cover_url.clone(),
            cover_explicit: self.cover_explicit,
            banner_url: self.banner_url.clone(),
            summary: self.summary.clone(),
            season: self.season,
            season_year: self.season_year,
            aired_on: self.aired_on,
            studio: self.studio.clone(),
            genres: self.genres.clone(),
            anilist_id: self.anilist_id,
            mal_id: self.mal_id,
            ..AnimeInput::default()
        }
    }
}

/// Where a manga stands. As with [`AnimeStatus`], reading one to its end is recorded by hand as a
/// [`ReadEntry`], never derived from a status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MangaStatus {
    Reading,
    /// Meant to be read one day.
    Planning,
    Paused,
    Dropped,
}

impl MangaStatus {
    pub const ALL: [Self; 4] = [Self::Reading, Self::Planning, Self::Paused, Self::Dropped];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reading => "reading",
            Self::Planning => "planning",
            Self::Paused => "paused",
            Self::Dropped => "dropped",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == value)
    }
}

/// What a manga is, as AniList tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MangaFormat {
    Manga,
    /// A light novel.
    Novel,
    OneShot,
}

impl MangaFormat {
    pub const ALL: [Self; 3] = [Self::Manga, Self::Novel, Self::OneShot];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manga => "manga",
            Self::Novel => "novel",
            Self::OneShot => "one_shot",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.as_str() == value)
    }
}

/// The editable part of a manga. Updates replace every field.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MangaInput {
    pub title: String,
    #[serde(default)]
    pub title_romaji: Option<String>,
    #[serde(default)]
    pub title_native: Option<String>,
    #[serde(default)]
    pub status: Option<MangaStatus>,
    #[serde(default)]
    pub format: Option<MangaFormat>,
    /// Where it comes from, as AniList says: `JP`, `KR`, `CN` or `TW`.
    #[serde(default)]
    pub country: Option<String>,
    /// How many there are. `None` while it goes on, or when nobody knows.
    #[serde(default)]
    pub chapters: Option<u32>,
    #[serde(default)]
    pub volumes: Option<u32>,
    /// The chapters the user read this time, counted by hand: the volumes, for one that
    /// [counts them](Self::counts_volumes).
    #[serde(default)]
    pub progress: u32,
    #[serde(default)]
    pub started_on: Option<NaiveDate>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub cover_explicit: bool,
    #[serde(default)]
    pub banner_url: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    /// When its first chapter came out.
    #[serde(default)]
    pub published_on: Option<NaiveDate>,
    /// Who wrote and drew it, as one line.
    #[serde(default)]
    pub authors: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub anilist_id: Option<i64>,
    #[serde(default)]
    pub mal_id: Option<i64>,
}

impl MangaInput {
    /// Whether it is counted by volume: a light novel, whose chapters nobody counts, when its
    /// volumes are known.
    pub fn counts_volumes(&self) -> bool {
        self.format == Some(MangaFormat::Novel) && self.chapters.is_none() && self.volumes.is_some()
    }

    /// How many there are of what it is counted by, when that is known.
    pub fn total(&self) -> Option<u32> {
        match self.counts_volumes() {
            true => self.volumes,
            false => self.chapters,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manga {
    pub id: i64,
    #[serde(flatten)]
    pub data: MangaInput,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// One time a manga was read to its end. Recorded only by the user.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadInput {
    pub manga_id: i64,
    #[serde(default)]
    pub started_on: Option<NaiveDate>,
    #[serde(default)]
    pub finished_on: Option<NaiveDate>,
    #[serde(default)]
    pub notes: String,
    /// 1 to 10, half stars.
    #[serde(default)]
    pub rating: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadEntry {
    pub id: i64,
    #[serde(flatten)]
    pub data: ReadInput,
}

/// A manga as AniList or MyAnimeList describes it, to add or to bring up to date. Nothing of it is
/// saved until the user adds it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MangaResult {
    #[serde(default)]
    pub source: MediaSource,
    pub anilist_id: Option<i64>,
    pub mal_id: Option<i64>,
    /// The English title when there is one, else the romaji.
    pub title: String,
    pub title_romaji: Option<String>,
    pub title_native: Option<String>,
    pub format: Option<MangaFormat>,
    pub country: Option<String>,
    pub chapters: Option<u32>,
    pub volumes: Option<u32>,
    pub published_on: Option<NaiveDate>,
    pub authors: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    pub summary: Option<String>,
    pub cover_url: Option<String>,
    /// AniList marks it as for adults.
    #[serde(default)]
    pub cover_explicit: bool,
    pub banner_url: Option<String>,
}

impl MangaResult {
    /// What adding it saves, before the user says where it stands.
    pub fn input(&self) -> MangaInput {
        MangaInput {
            title: self.title.clone(),
            title_romaji: self.title_romaji.clone(),
            title_native: self.title_native.clone(),
            format: self.format,
            country: self.country.clone(),
            chapters: self.chapters,
            volumes: self.volumes,
            cover_url: self.cover_url.clone(),
            cover_explicit: self.cover_explicit,
            banner_url: self.banner_url.clone(),
            summary: self.summary.clone(),
            published_on: self.published_on,
            authors: self.authors.clone(),
            genres: self.genres.clone(),
            anilist_id: self.anilist_id,
            mal_id: self.mal_id,
            ..MangaInput::default()
        }
    }
}

/// Where a comic stands. As with [`MangaStatus`], reading one to its end is recorded by hand as a
/// [`ComicReadEntry`], never derived from a status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComicStatus {
    Reading,
    /// Meant to be read one day.
    Planning,
    Paused,
    Dropped,
}

impl ComicStatus {
    pub const ALL: [Self; 4] = [Self::Reading, Self::Planning, Self::Paused, Self::Dropped];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reading => "reading",
            Self::Planning => "planning",
            Self::Paused => "paused",
            Self::Dropped => "dropped",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == value)
    }
}

/// The editable part of a comic: one series, or one book, as Comic Vine counts its volumes. "Batman"
/// of 2016 and "Absolute Batman" are two. Updates replace every field.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ComicInput {
    pub title: String,
    #[serde(default)]
    pub status: Option<ComicStatus>,
    /// How many came out until now. `None` when nobody knows.
    #[serde(default)]
    pub issues: Option<u32>,
    /// More are coming, so the issues there are now are not all there will be.
    #[serde(default)]
    pub is_ongoing: bool,
    /// The issues the user read this time, counted by hand.
    #[serde(default)]
    pub progress: u32,
    #[serde(default)]
    pub started_on: Option<NaiveDate>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub cover_explicit: bool,
    #[serde(default)]
    pub banner_url: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    /// The year its first issue came out, which tells it from another of the same name.
    #[serde(default)]
    pub start_year: Option<i32>,
    /// When its first issue came out.
    #[serde(default)]
    pub published_on: Option<NaiveDate>,
    #[serde(default)]
    pub publisher: Option<String>,
    /// Who wrote and drew its first issue, as one line.
    #[serde(default)]
    pub authors: Option<String>,
    #[serde(default)]
    pub comicvine_id: Option<i64>,
}

impl ComicInput {
    /// How many there are in all, when that is known: not while more are coming.
    pub fn total(&self) -> Option<u32> {
        self.issues.filter(|_| !self.is_ongoing)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comic {
    pub id: i64,
    #[serde(flatten)]
    pub data: ComicInput,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// One time a comic was read to its end. Recorded only by the user.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ComicReadInput {
    pub comic_id: i64,
    #[serde(default)]
    pub started_on: Option<NaiveDate>,
    #[serde(default)]
    pub finished_on: Option<NaiveDate>,
    #[serde(default)]
    pub notes: String,
    /// 1 to 10, half stars.
    #[serde(default)]
    pub rating: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComicReadEntry {
    pub id: i64,
    #[serde(flatten)]
    pub data: ComicReadInput,
}

/// A comic as Comic Vine describes it, to add or to bring up to date. Nothing of it is saved until
/// the user adds it. A search leaves out what takes more than one question: who made it, the day it
/// came out and whether it goes on.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ComicResult {
    pub comicvine_id: i64,
    pub title: String,
    pub issues: Option<u32>,
    #[serde(default)]
    pub is_ongoing: bool,
    pub start_year: Option<i32>,
    pub published_on: Option<NaiveDate>,
    pub publisher: Option<String>,
    pub authors: Option<String>,
    pub summary: Option<String>,
    pub cover_url: Option<String>,
}

impl ComicResult {
    /// What adding it saves, before the user says where it stands.
    pub fn input(&self) -> ComicInput {
        ComicInput {
            title: self.title.clone(),
            issues: self.issues,
            is_ongoing: self.is_ongoing,
            cover_url: self.cover_url.clone(),
            summary: self.summary.clone(),
            start_year: self.start_year,
            published_on: self.published_on,
            publisher: self.publisher.clone(),
            authors: self.authors.clone(),
            comicvine_id: Some(self.comicvine_id),
            ..ComicInput::default()
        }
    }
}

/// Where a film stands. As with [`AnimeStatus`], watching one to its end is recorded by
/// hand as a [`FilmWatchEntry`], never derived from a status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilmStatus {
    Watching,
    /// Meant to be watched one day.
    Planning,
    Paused,
    Dropped,
}

impl FilmStatus {
    pub const ALL: [Self; 4] = [Self::Watching, Self::Planning, Self::Paused, Self::Dropped];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Watching => "watching",
            Self::Planning => "planning",
            Self::Paused => "paused",
            Self::Dropped => "dropped",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == value)
    }
}

/// The editable part of a film, which has nothing to count. Updates replace every field.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FilmInput {
    pub title: String,
    /// In the language it was made in.
    #[serde(default)]
    pub title_original: Option<String>,
    #[serde(default)]
    pub status: Option<FilmStatus>,
    #[serde(default)]
    pub started_on: Option<NaiveDate>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub cover_explicit: bool,
    #[serde(default)]
    pub banner_url: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    /// When it came out.
    #[serde(default)]
    pub released_on: Option<NaiveDate>,
    /// How long it is.
    #[serde(default)]
    pub minutes: Option<u32>,
    /// Who directed it, as one line.
    #[serde(default)]
    pub directors: Option<String>,
    /// Who made it.
    #[serde(default)]
    pub studio: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub tmdb_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Film {
    pub id: i64,
    #[serde(flatten)]
    pub data: FilmInput,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// One time a film was watched to its end. Recorded only by the user.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FilmWatchInput {
    pub film_id: i64,
    #[serde(default)]
    pub started_on: Option<NaiveDate>,
    #[serde(default)]
    pub finished_on: Option<NaiveDate>,
    #[serde(default)]
    pub notes: String,
    /// 1 to 10, half stars.
    #[serde(default)]
    pub rating: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilmWatchEntry {
    pub id: i64,
    #[serde(flatten)]
    pub data: FilmWatchInput,
}

/// A film as TMDB describes it, to add or to bring up to date. Nothing of it is saved
/// until the user adds it. A search leaves out what takes more than one question: how long
/// it is, who made it and its genres.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FilmResult {
    pub tmdb_id: i64,
    pub title: String,
    pub title_original: Option<String>,
    pub released_on: Option<NaiveDate>,
    pub minutes: Option<u32>,
    pub directors: Option<String>,
    pub studio: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    pub summary: Option<String>,
    pub cover_url: Option<String>,
    /// TMDB marks it as for adults.
    #[serde(default)]
    pub cover_explicit: bool,
    pub banner_url: Option<String>,
}

impl FilmResult {
    /// What adding it saves, before the user says where it stands.
    pub fn input(&self) -> FilmInput {
        FilmInput {
            title: self.title.clone(),
            title_original: self.title_original.clone(),
            cover_url: self.cover_url.clone(),
            cover_explicit: self.cover_explicit,
            banner_url: self.banner_url.clone(),
            summary: self.summary.clone(),
            released_on: self.released_on,
            minutes: self.minutes,
            directors: self.directors.clone(),
            studio: self.studio.clone(),
            genres: self.genres.clone(),
            tmdb_id: Some(self.tmdb_id),
            ..FilmInput::default()
        }
    }
}

/// Where a series stands. As with [`AnimeStatus`], watching one to its end is recorded by
/// hand as a [`SeriesWatchEntry`], never derived from a status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeriesStatus {
    Watching,
    /// Meant to be watched one day.
    Planning,
    Paused,
    Dropped,
}

impl SeriesStatus {
    pub const ALL: [Self; 4] = [Self::Watching, Self::Planning, Self::Paused, Self::Dropped];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Watching => "watching",
            Self::Planning => "planning",
            Self::Paused => "paused",
            Self::Dropped => "dropped",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == value)
    }
}

/// The editable part of a series, all of whose seasons are one. Updates replace every field.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SeriesInput {
    pub title: String,
    /// In the language it was made in.
    #[serde(default)]
    pub title_original: Option<String>,
    #[serde(default)]
    pub status: Option<SeriesStatus>,
    /// How many aired until now, of every season. `None` when nobody knows.
    #[serde(default)]
    pub episodes: Option<u32>,
    /// How many episodes each season has, in order, to say which one a count is at. Without the
    /// specials, which nobody counts.
    #[serde(default)]
    pub seasons: Vec<u32>,
    /// More are coming, so the episodes there are now are not all there will be.
    #[serde(default)]
    pub is_ongoing: bool,
    /// The episodes the user watched this time, counted by hand from the first of all.
    #[serde(default)]
    pub progress: u32,
    #[serde(default)]
    pub started_on: Option<NaiveDate>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub cover_explicit: bool,
    #[serde(default)]
    pub banner_url: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    /// The day of the first episode.
    #[serde(default)]
    pub released_on: Option<NaiveDate>,
    /// How long an episode is.
    #[serde(default)]
    pub minutes: Option<u32>,
    /// Who created it, as one line.
    #[serde(default)]
    pub creators: Option<String>,
    /// Where it airs.
    #[serde(default)]
    pub network: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub tmdb_id: Option<i64>,
}

impl SeriesInput {
    /// How many episodes there are in all, when that is known: not while more are coming.
    pub fn total(&self) -> Option<u32> {
        self.episodes.filter(|_| !self.is_ongoing)
    }

    /// The season and the episode of it that `episode`, counted from the first of all, is.
    pub fn place_of(&self, episode: u32) -> Option<(u32, u32)> {
        let mut left = episode.checked_sub(1)?;
        for (season, &episodes) in (1..).zip(&self.seasons) {
            if left < episodes {
                return Some((season, left + 1));
            }
            left -= episodes;
        }
        None
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Series {
    pub id: i64,
    #[serde(flatten)]
    pub data: SeriesInput,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// One time a series was watched to its end. Recorded only by the user.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SeriesWatchInput {
    pub series_id: i64,
    #[serde(default)]
    pub started_on: Option<NaiveDate>,
    #[serde(default)]
    pub finished_on: Option<NaiveDate>,
    #[serde(default)]
    pub notes: String,
    /// 1 to 10, half stars.
    #[serde(default)]
    pub rating: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeriesWatchEntry {
    pub id: i64,
    #[serde(flatten)]
    pub data: SeriesWatchInput,
}

/// A series as TMDB describes it, to add or to bring up to date. Nothing of it is saved
/// until the user adds it. A search leaves out what takes more than one question: the episodes, how
/// long it is, who made it and its genres.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SeriesResult {
    pub tmdb_id: i64,
    pub title: String,
    pub title_original: Option<String>,
    pub episodes: Option<u32>,
    #[serde(default)]
    pub seasons: Vec<u32>,
    #[serde(default)]
    pub is_ongoing: bool,
    pub released_on: Option<NaiveDate>,
    pub minutes: Option<u32>,
    pub creators: Option<String>,
    pub network: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    pub summary: Option<String>,
    pub cover_url: Option<String>,
    /// TMDB marks it as for adults.
    #[serde(default)]
    pub cover_explicit: bool,
    pub banner_url: Option<String>,
}

impl SeriesResult {
    /// What adding it saves, before the user says where it stands.
    pub fn input(&self) -> SeriesInput {
        SeriesInput {
            title: self.title.clone(),
            title_original: self.title_original.clone(),
            episodes: self.episodes,
            seasons: self.seasons.clone(),
            is_ongoing: self.is_ongoing,
            cover_url: self.cover_url.clone(),
            cover_explicit: self.cover_explicit,
            banner_url: self.banner_url.clone(),
            summary: self.summary.clone(),
            released_on: self.released_on,
            minutes: self.minutes,
            creators: self.creators.clone(),
            network: self.network.clone(),
            genres: self.genres.clone(),
            tmdb_id: Some(self.tmdb_id),
            ..SeriesInput::default()
        }
    }
}

/// Everything the desktop app needs, fetched in one request.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub games: Vec<Game>,
    pub finished: Vec<FinishedEntry>,
    pub platform_games: Vec<PlatformGame>,
    #[serde(default)]
    pub collections: Vec<Collection>,
    /// The games the user means to start next, the first first.
    #[serde(default)]
    pub up_next: Vec<i64>,
    /// The user's own images: those of the games, then of each kind of media, each
    /// gallery in the order they were added.
    #[serde(default)]
    pub gallery: Vec<GalleryImage>,
    #[serde(default)]
    pub anime: Vec<Anime>,
    /// Each time an anime was watched to its end, the latest first.
    #[serde(default)]
    pub watched: Vec<WatchEntry>,
    #[serde(default)]
    pub manga: Vec<Manga>,
    /// Each time a manga was read to its end, the latest first.
    #[serde(default)]
    pub read: Vec<ReadEntry>,
    #[serde(default)]
    pub comics: Vec<Comic>,
    /// Each time a comic was read to its end, the latest first.
    #[serde(default)]
    pub comic_reads: Vec<ComicReadEntry>,
    #[serde(default)]
    pub films: Vec<Film>,
    /// Each time a film was watched to its end, the latest first.
    #[serde(default)]
    pub film_watches: Vec<FilmWatchEntry>,
    #[serde(default)]
    pub series: Vec<Series>,
    /// Each time a series was watched to its end, the latest first.
    #[serde(default)]
    pub series_watches: Vec<SeriesWatchEntry>,
}

/// The kinds of file a gallery takes, by the extension its files are saved with.
pub const GALLERY_FORMATS: [&str; 4] = ["png", "jpg", "webp", "gif"];

/// What an image of the gallery is of. The games come first, as the gallery lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GalleryOwner {
    #[serde(rename = "game_id")]
    Game(i64),
    #[serde(rename = "anime_id")]
    Anime(i64),
    #[serde(rename = "manga_id")]
    Manga(i64),
    #[serde(rename = "comic_id")]
    Comic(i64),
    #[serde(rename = "film_id")]
    Film(i64),
    #[serde(rename = "series_id")]
    Series(i64),
}

impl GalleryOwner {
    /// The route its images are added at.
    pub fn route(self) -> String {
        let (kind, id) = match self {
            Self::Game(id) => ("games", id),
            Self::Anime(id) => ("anime", id),
            Self::Manga(id) => ("manga", id),
            Self::Comic(id) => ("comics", id),
            Self::Film(id) => ("films", id),
            Self::Series(id) => ("series", id),
        };
        format!("{kind}/{id}/gallery")
    }

    pub fn game(self) -> Option<i64> {
        match self {
            Self::Game(id) => Some(id),
            _ => None,
        }
    }

    pub fn anime(self) -> Option<i64> {
        match self {
            Self::Anime(id) => Some(id),
            _ => None,
        }
    }

    pub fn manga(self) -> Option<i64> {
        match self {
            Self::Manga(id) => Some(id),
            _ => None,
        }
    }

    pub fn comic(self) -> Option<i64> {
        match self {
            Self::Comic(id) => Some(id),
            _ => None,
        }
    }

    pub fn film(self) -> Option<i64> {
        match self {
            Self::Film(id) => Some(id),
            _ => None,
        }
    }

    pub fn series(self) -> Option<i64> {
        match self {
            Self::Series(id) => Some(id),
            _ => None,
        }
    }
}

/// A screenshot or image the user added of what is in the catalogue, which only names it: the file is
/// kept by the desktop, named by `hash`, the SHA-256 of its bytes in lower-case hex, and `format`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GalleryImage {
    pub id: i64,
    /// Written as `game_id`, `anime_id`, `manga_id`, `comic_id`, `film_id` or `series_id`: before
    /// version 7 there was only the first.
    #[serde(flatten)]
    pub owner: GalleryOwner,
    pub hash: String,
    /// One of [`GALLERY_FORMATS`].
    pub format: String,
    pub added_at: DateTime<Utc>,
    /// What the user wrote about it. Missing from backups older than version 4.
    #[serde(default)]
    pub note: String,
}

impl GalleryImage {
    /// The name of its file.
    pub fn file_name(&self) -> String {
        format!("{}.{}", self.hash, self.format)
    }
}

/// What the user writes about an image of the gallery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GalleryNote {
    pub note: String,
}

/// An image to add to a gallery, already kept by the desktop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GalleryInput {
    pub hash: String,
    pub format: String,
}

impl GalleryInput {
    /// Whether it names a file as the gallery names them.
    pub fn is_valid(&self) -> bool {
        self.hash.len() == 64
            && self
                .hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            && GALLERY_FORMATS.contains(&self.format.as_str())
    }
}

/// A group of games the user made, such as "Soulslike" or "Jogos de infância". A game may be in
/// any number of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    pub id: i64,
    pub name: String,
    /// In the order the user put them in, else the one they were added in.
    pub game_ids: Vec<i64>,
    pub created_at: DateTime<Utc>,
    /// The tier of each game the user ranked, which makes the collection a tier list. Missing from
    /// backups older than version 5.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tiers: BTreeMap<i64, Tier>,
}

/// A tier of a tier list, the best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    S,
    A,
    B,
    C,
    D,
}

impl Tier {
    pub const ALL: [Self; 5] = [Self::S, Self::A, Self::B, Self::C, Self::D];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::S => "s",
            Self::A => "a",
            Self::B => "b",
            Self::C => "c",
            Self::D => "d",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tier| tier.as_str() == value)
    }

    /// As tier lists write it.
    pub fn letter(self) -> &'static str {
        match self {
            Self::S => "S",
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
        }
    }
}

/// The tier a game gets in a collection, or none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionTier {
    pub tier: Option<Tier>,
}

/// What the user names a collection.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CollectionInput {
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Igdb,
    Vndb,
    Steam,
}

impl Provider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Igdb => "igdb",
            Self::Vndb => "vndb",
            Self::Steam => "steam",
        }
    }
}

/// A game found in a metadata provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchResult {
    pub provider: Provider,
    pub external_id: String,
    pub title: String,
    /// Other names the provider knows, used only for matching.
    #[serde(default)]
    pub alternative_titles: Vec<String>,
    pub cover_url: Option<String>,
    pub cover_explicit: bool,
    pub hero_url: Option<String>,
    pub summary: Option<String>,
    pub release_date: Option<NaiveDate>,
    pub developer: Option<String>,
    pub genres: Vec<String>,
    pub platforms: Vec<String>,
}

impl SearchResult {
    /// Copies provider metadata into `input`. What the user typed (title, status, dates,
    /// notes) is left alone, and a field the provider does not know keeps its value.
    pub fn apply_to(&self, input: &mut GameInput) {
        if self.cover_url.is_some() {
            input.cover_url = self.cover_url.clone();
            input.cover_explicit = self.cover_explicit;
        }
        replace_if_some(&mut input.hero_url, &self.hero_url);
        replace_if_some(&mut input.summary, &self.summary);
        replace_if_some(&mut input.release_date, &self.release_date);
        replace_if_some(&mut input.developer, &self.developer);
        if !self.genres.is_empty() {
            input.genres = self.genres.clone();
        }
        match self.provider {
            Provider::Igdb => input.igdb_id = self.external_id.parse().ok(),
            Provider::Steam => input.steam_app_id = self.external_id.parse().ok(),
            Provider::Vndb => input.vndb_id = Some(self.external_id.clone()),
        }
    }

    /// [`Self::apply_to`] for only what `input` is missing: what it already has, which the user may
    /// have chosen, stays.
    pub fn fill(&self, input: &mut GameInput) {
        if input.cover_url.is_none() && self.cover_url.is_some() {
            input.cover_url = self.cover_url.clone();
            input.cover_explicit = self.cover_explicit;
        }
        fill_if_none(&mut input.hero_url, &self.hero_url);
        fill_if_none(&mut input.summary, &self.summary);
        fill_if_none(&mut input.release_date, &self.release_date);
        fill_if_none(&mut input.developer, &self.developer);
        if input.genres.is_empty() {
            input.genres = self.genres.clone();
        }
        let id = &self.external_id;
        match self.provider {
            Provider::Igdb => input.igdb_id = input.igdb_id.or(id.parse().ok()),
            Provider::Steam => input.steam_app_id = input.steam_app_id.or(id.parse().ok()),
            Provider::Vndb => fill_if_none(&mut input.vndb_id, &Some(id.clone())),
        }
    }
}

fn fill_if_none<T: Clone>(target: &mut Option<T>, source: &Option<T>) {
    if target.is_none() {
        target.clone_from(source);
    }
}

fn replace_if_some<T: Clone>(target: &mut Option<T>, source: &Option<T>) {
    if source.is_some() {
        target.clone_from(source);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtworkKind {
    Cover,
    Hero,
    /// The name of the game as drawn by its artists, over nothing.
    Logo,
}

/// Where images to choose from come from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtworkSource {
    #[default]
    Steamgriddb,
    Rawg,
}

/// A game of an [`ArtworkSource`], found by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtworkGame {
    /// The id at the source.
    pub id: i64,
    pub name: String,
    pub year: Option<i32>,
}

/// An image offered by an [`ArtworkSource`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artwork {
    pub url: String,
    pub thumb_url: String,
    pub explicit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrophyGrade {
    Bronze,
    Silver,
    Gold,
    Platinum,
}

/// One Steam achievement or PlayStation trophy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Achievement {
    pub name: String,
    /// Withheld by some sources while a hidden achievement is locked.
    pub description: Option<String>,
    pub icon_url: Option<String>,
    pub unlocked: bool,
    pub unlocked_at: Option<DateTime<Utc>>,
    /// The source keeps it secret until it is unlocked.
    pub hidden: bool,
    /// PlayStation only.
    pub grade: Option<TrophyGrade>,
    /// Percent of players who have it.
    pub rarity: Option<f32>,
}

/// The achievements of one account game linked to a catalogue game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AchievementSet {
    pub platform: Platform,
    pub external_id: String,
    pub name: String,
    pub achievements: Vec<Achievement>,
}

/// Achievements of a game, and the accounts that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AchievementReport {
    pub sets: Vec<AchievementSet>,
    /// One line per account that failed. The others are still shown.
    pub errors: Vec<String>,
}

/// Who the user is on a connected account, for the sidebar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccountProfile {
    pub platform: Platform,
    pub name: String,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Presence {
    Online,
    Away,
    /// Or hiding it: the platforms do not tell the two apart.
    Offline,
}

/// The game a friend has open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriendGame {
    pub name: String,
    /// Only for games of the Steam store.
    pub steam_app_id: Option<i64>,
}

/// A friend the user has on a connected account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Friend {
    /// The id at the platform.
    pub id: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub presence: Presence,
    pub game: Option<FriendGame>,
    /// The console in use, such as "PS5".
    pub system: Option<String>,
    pub last_seen: Option<DateTime<Utc>>,
}

/// Why the friends of an account could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FriendsProblem {
    /// The friend list of the user is not public, which Steam requires.
    PrivateList,
    /// The platform refused the sign-in.
    Expired,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountFriends {
    pub platform: Platform,
    pub friends: Vec<Friend>,
    pub problem: Option<FriendsProblem>,
}

/// A friend who has a game: on Steam, with how long they have played it; on PlayStation, with how
/// many of its trophies they earned. Only friends who show these can be told apart; the others are
/// left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriendOwner {
    /// The id at the platform.
    pub id: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub playtime_minutes: i64,
    #[serde(default = "steam")]
    pub platform: Platform,
    /// Of the trophies, in percent. PlayStation only.
    #[serde(default)]
    pub trophy_progress: Option<u8>,
}

fn steam() -> Platform {
    Platform::Steam
}

/// What a game costs on Steam now, in cents of `currency`. Free games have none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorePrice {
    pub steam_app_id: i64,
    pub currency: String,
    /// Before the discount.
    pub initial: i64,
    pub current: i64,
    pub discount_percent: u8,
    /// As the store writes them, such as "R$ 199,90".
    pub initial_formatted: String,
    pub current_formatted: String,
}

/// Games of the catalogue to fold into another one: the same game, added twice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MergeGames {
    pub from: Vec<i64>,
}

/// A game just removed from the catalogue, with what hung on it, for the user to take the removal
/// back. Ids are kept, so that what pointed to it points to it again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemovedGame {
    pub game: Game,
    pub finished: Vec<FinishedEntry>,
    /// The account games that stood for it, and the playthrough each stood for.
    pub accounts: Vec<GameLink>,
    /// The collections it was in, with their games as they were.
    pub collections: Vec<Collection>,
    /// The games to play next as they were, when it was one of them; else empty.
    pub up_next: Vec<i64>,
    pub gallery: Vec<GalleryImage>,
}

/// An anime just removed from the catalogue, with its watches and images, for the user to take the removal back.
/// Ids are kept, as in [`RemovedGame`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemovedAnime {
    pub anime: Anime,
    pub watched: Vec<WatchEntry>,
    #[serde(default)]
    pub gallery: Vec<GalleryImage>,
}

/// A manga just removed from the catalogue, with its reads and images.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemovedManga {
    pub manga: Manga,
    pub read: Vec<ReadEntry>,
    #[serde(default)]
    pub gallery: Vec<GalleryImage>,
}

/// A comic just removed from the catalogue, with its reads and images.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemovedComic {
    pub comic: Comic,
    pub read: Vec<ComicReadEntry>,
    #[serde(default)]
    pub gallery: Vec<GalleryImage>,
}

/// A film just removed from the catalogue, with its watches and images.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemovedFilm {
    pub film: Film,
    pub watched: Vec<FilmWatchEntry>,
    #[serde(default)]
    pub gallery: Vec<GalleryImage>,
}

/// A series just removed from the catalogue, with its watches and images.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemovedSeries {
    pub series: Series,
    pub watched: Vec<SeriesWatchEntry>,
    #[serde(default)]
    pub gallery: Vec<GalleryImage>,
}

/// An account game that stood for a game of the catalogue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameLink {
    pub platform: Platform,
    pub external_id: String,
    pub finished_id: Option<i64>,
}

/// What a game of the PlayStation Store costs in the region of the account, and what PlayStation
/// Plus gives of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayStationOffer {
    pub product_id: String,
    /// What anyone pays. None for a game not for sale, as one only in a subscription.
    pub price: Option<OfferPrice>,
    /// What a member of PlayStation Plus pays, when the store gives members a price of their own.
    pub plus_price: Option<OfferPrice>,
    /// The tier of PlayStation Plus whose catalogue has the game, to play while subscribed.
    pub catalog: Option<PlusTier>,
    /// When the discount of `price` ends.
    pub sale_ends: Option<DateTime<Utc>>,
}

/// The offer of the PlayStation Store for a game wished elsewhere, found by its title.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoundOffer {
    /// As it was asked for.
    pub title: String,
    pub offer: PlayStationOffer,
}

/// A price of the PlayStation Store, in cents of `currency`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OfferPrice {
    pub currency: String,
    /// Before the discount.
    pub initial: i64,
    pub current: i64,
    pub discount_percent: u8,
    /// As the store writes them, such as "R$71,50".
    pub initial_formatted: String,
    pub current_formatted: String,
}

/// The tiers of PlayStation Plus, from the one with the fewest games.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlusTier {
    Essential,
    Extra,
    Deluxe,
}

/// What Steam charged for a game on a day the app looked, in cents of `currency`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PricePoint {
    pub seen_on: NaiveDate,
    pub currency: String,
    pub current: i64,
    /// Before the discount.
    pub initial: i64,
    pub discount_percent: u8,
}

/// A picture of a game being played.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Screenshot {
    pub url: String,
    pub thumb_url: String,
    /// Flagged as sexual or violent by its source.
    pub explicit: bool,
}

/// What Steam players think of a game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reviews {
    /// In the words of the store, such as "Muito positivas".
    pub label: String,
    pub percent_positive: u8,
    pub count: u32,
}

/// How a store presents a game. Read when the user looks at it and never stored.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Showcase {
    pub summary: Option<String>,
    pub release_date: Option<NaiveDate>,
    pub developers: Vec<String>,
    pub publishers: Vec<String>,
    /// Genres, or the tags players gave it.
    pub tags: Vec<String>,
    pub reviews: Option<Reviews>,
    pub screenshots: Vec<Screenshot>,
    /// Wide art of the game, for the top of its page.
    #[serde(default)]
    pub hero_url: Option<String>,
    /// The languages it speaks, and how much of it in each. Only the Steam store says.
    #[serde(default)]
    pub languages: Vec<Language>,
    /// What a computer needs to run it, as the Steam store lists it.
    #[serde(default)]
    pub requirements: Option<Requirements>,
    /// What the Steam store sells for it apart from the game.
    #[serde(default)]
    pub dlcs: Vec<Dlc>,
}

/// One language of a game and how much of it is in that language.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Language {
    /// A BCP 47 tag, such as `pt-BR` or `zh-Hans`.
    pub tag: String,
    pub interface: bool,
    pub subtitles: bool,
    pub audio: bool,
}

/// The lowest and the advised computer for a game.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Requirements {
    pub minimum: Vec<Requirement>,
    pub recommended: Vec<Requirement>,
}

/// One line of [`Requirements`]: "Memória", "8 GB de RAM". Some lines have no label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Requirement {
    pub label: Option<String>,
    pub value: String,
}

/// Downloadable content, an expansion or a pack, as the Steam store sells it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dlc {
    pub steam_app_id: i64,
    pub name: String,
    pub image_url: Option<String>,
    /// As the store writes it, such as "R$ 124,95". Free content and what is not sold have none.
    pub price: Option<String>,
}

/// A text to put into Brazilian Portuguese.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslationRequest {
    pub text: String,
    /// Only a translation made before, which spends nothing of the translator's monthly quota.
    #[serde(default)]
    pub cached_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Translation {
    pub text: String,
}

/// Which integrations have credentials on the server.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrationStatus {
    pub igdb: bool,
    /// The user's list. Searching VNDB needs no configuration.
    pub vndb: bool,
    pub steam: bool,
    pub playstation: bool,
    /// Sony refused the last sign-in, so `PSN_NPSSO` is wrong or has expired.
    #[serde(default)]
    pub playstation_expired: bool,
    pub steamgriddb: bool,
    #[serde(default)]
    pub rawg: bool,
    /// Translates descriptions into Portuguese when asked.
    #[serde(default)]
    pub deepl: bool,
    /// MyAnimeList, a second source of anime and manga. AniList needs no configuration.
    #[serde(default)]
    pub mal: bool,
    /// Where the comics are looked up.
    #[serde(default)]
    pub comicvine: bool,
    /// Where the films and the series are looked up.
    #[serde(default)]
    pub tmdb: bool,
}

/// A service whose answers are kept apart, to tell whether it works and not only whether it has
/// credentials. Only calls made on the user's keys count for the services that take them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Service {
    Igdb,
    Vndb,
    Steam,
    Playstation,
    Steamgriddb,
    Rawg,
    Hltb,
    Deepl,
    Anilist,
    Mal,
    Kitsu,
    ComicVine,
    Tmdb,
}

impl Service {
    pub const ALL: [Self; 13] = [
        Self::Igdb,
        Self::Vndb,
        Self::Steam,
        Self::Playstation,
        Self::Steamgriddb,
        Self::Rawg,
        Self::Hltb,
        Self::Deepl,
        Self::Anilist,
        Self::Mal,
        Self::Kitsu,
        Self::ComicVine,
        Self::Tmdb,
    ];

    /// As it goes in a path of the API.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Igdb => "igdb",
            Self::Vndb => "vndb",
            Self::Steam => "steam",
            Self::Playstation => "playstation",
            Self::Steamgriddb => "steamgriddb",
            Self::Rawg => "rawg",
            Self::Hltb => "hltb",
            Self::Deepl => "deepl",
            Self::Anilist => "anilist",
            Self::Mal => "mal",
            Self::Kitsu => "kitsu",
            Self::ComicVine => "comic_vine",
            Self::Tmdb => "tmdb",
        }
    }
}

/// How a service answered since the app opened: when it last worked and when it last failed, and
/// why. Whichever is later is how it is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceHealth {
    pub service: Service,
    pub worked_at: Option<DateTime<Utc>>,
    pub failed_at: Option<DateTime<Utc>>,
    pub error: Option<String>,
}

impl ServiceHealth {
    pub fn new(service: Service) -> Self {
        Self {
            service,
            worked_at: None,
            failed_at: None,
            error: None,
        }
    }

    /// Whether the last answer was a failure.
    pub fn is_failing(&self) -> bool {
        match (self.failed_at, self.worked_at) {
            (Some(failed), Some(worked)) => failed > worked,
            (Some(_), None) => true,
            (None, _) => false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncReport {
    pub total: usize,
    /// Why the wishlist could not be read. The rest was synced and the previous wishlist kept.
    #[serde(default)]
    pub wishlist_error: Option<String>,
    /// Why the games lent by the Steam family could not be read. The previous ones were kept.
    #[serde(default)]
    pub family_error: Option<String>,
}

/// Outcome of automatic metadata matching. `game` is `None` when nothing matched safely.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchReport {
    pub game: Option<Game>,
}

/// Version of [`Backup`] this build writes. Raise it when a change would make an older
/// server read a backup wrongly; a server refuses backups newer than it knows. 6 brought the anime
/// and the manga, which an older one would leave out without a word; 7, the images of both, which an
/// older one cannot read; 8, the comics; 9, the films and the series.
pub const BACKUP_VERSION: u32 = 9;

/// Everything the database holds, as `GET /api/backup` returns it and `POST /api/restore`
/// takes it back. Ids are kept, so the links between games, playthroughs and account games
/// survive a restore.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Backup {
    pub version: u32,
    pub created_at: DateTime<Utc>,
    pub games: Vec<Game>,
    pub finished: Vec<FinishedEntry>,
    /// Their `hidden` flag and their `artwork` are ignored on restore: the two lists below are what
    /// counts.
    #[serde(deserialize_with = "current_accounts")]
    pub platform_games: Vec<PlatformGame>,
    #[serde(deserialize_with = "current_accounts")]
    pub hidden_platform_games: Vec<HiddenPlatformGame>,
    /// Missing from backups older than it.
    #[serde(default, deserialize_with = "current_accounts")]
    pub account_artwork: Vec<AccountArtwork>,
    /// Missing from backups older than version 3.
    #[serde(default)]
    pub collections: Vec<Collection>,
    /// Missing from backups older than version 3.
    #[serde(default)]
    pub up_next: Vec<i64>,
    /// What the gallery names, without the files: a zip carries those beside the JSON.
    #[serde(default)]
    pub gallery: Vec<GalleryImage>,
    /// Missing from backups older than version 6.
    #[serde(default)]
    pub anime: Vec<Anime>,
    #[serde(default)]
    pub watched: Vec<WatchEntry>,
    #[serde(default)]
    pub manga: Vec<Manga>,
    #[serde(default)]
    pub read: Vec<ReadEntry>,
    /// Missing from backups older than version 8.
    #[serde(default)]
    pub comics: Vec<Comic>,
    #[serde(default)]
    pub comic_reads: Vec<ComicReadEntry>,
    /// Missing from backups older than version 9.
    #[serde(default)]
    pub films: Vec<Film>,
    #[serde(default)]
    pub film_watches: Vec<FilmWatchEntry>,
    #[serde(default)]
    pub series: Vec<Series>,
    #[serde(default)]
    pub series_watches: Vec<SeriesWatchEntry>,
    /// What the desktop keeps beside the catalogue: the profile and the settings, never a key. The
    /// backend neither writes nor reads it, so it is missing from what `GET /api/backup` returns
    /// and from backups older than it, which restore the catalogue alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop: Option<serde_json::Value>,
}

/// Accounts the app read once and no longer does. Older backups still name them.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum RetiredPlatform {
    Jast,
}

/// Leaves out what a backup holds of a [`RetiredPlatform`], which a restore has nowhere to put.
/// Anything else that does not read is still an error.
fn current_accounts<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    #[derive(Deserialize)]
    struct Retired {
        #[allow(dead_code)]
        platform: RetiredPlatform,
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Entry<T> {
        Current(T),
        Retired(#[allow(dead_code)] Retired),
    }
    let entries = Vec::<Entry<T>>::deserialize(deserializer)?;
    Ok(entries
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Current(item) => Some(item),
            Entry::Retired(_) => None,
        })
        .collect())
}

impl Backup {
    /// Whether it is of a catalogue with nothing in it, as on the first run of the app.
    pub fn is_empty(&self) -> bool {
        self.games.is_empty()
            && self.finished.is_empty()
            && self.platform_games.is_empty()
            && self.hidden_platform_games.is_empty()
            && self.account_artwork.is_empty()
            && self.collections.is_empty()
            && self.up_next.is_empty()
            && self.gallery.is_empty()
            && self.anime.is_empty()
            && self.watched.is_empty()
            && self.manga.is_empty()
            && self.read.is_empty()
            && self.comics.is_empty()
            && self.comic_reads.is_empty()
            && self.films.is_empty()
            && self.film_watches.is_empty()
            && self.series.is_empty()
            && self.series_watches.is_empty()
    }
}

/// An account game the user hid. It may name a game that is no longer in the account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HiddenPlatformGame {
    pub platform: Platform,
    pub external_id: String,
    pub hidden_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub error: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A catalogue of one kind of media alone is not empty: the automatic backups skip an empty one.
    #[test]
    fn a_backup_of_one_kind_of_media_alone_is_not_empty() {
        let empty = r#"{ "version": 6, "created_at": "2026-12-21T00:00:00Z", "games": [],
            "finished": [], "platform_games": [], "hidden_platform_games": [] }"#;
        let empty: Backup = serde_json::from_str(empty).unwrap();
        assert!(empty.is_empty());
        let now = Utc::now();
        let mut anime = empty.clone();
        anime.anime.push(Anime {
            id: 1,
            data: AnimeInput {
                title: "Mushishi".into(),
                ..AnimeInput::default()
            },
            created_at: now,
            updated_at: now,
        });
        assert!(!anime.is_empty());
        let mut manga = empty.clone();
        manga.manga.push(Manga {
            id: 1,
            data: MangaInput {
                title: "Vagabond".into(),
                ..MangaInput::default()
            },
            created_at: now,
            updated_at: now,
        });
        assert!(!manga.is_empty());
        let mut comics = empty.clone();
        comics.comics.push(Comic {
            id: 1,
            data: ComicInput {
                title: "Absolute Batman".into(),
                ..ComicInput::default()
            },
            created_at: now,
            updated_at: now,
        });
        assert!(!comics.is_empty());
        let mut films = empty.clone();
        films.films.push(Film {
            id: 1,
            data: FilmInput {
                title: "Matrix".into(),
                ..FilmInput::default()
            },
            created_at: now,
            updated_at: now,
        });
        assert!(!films.is_empty());
        let mut series = empty.clone();
        series.series.push(Series {
            id: 1,
            data: SeriesInput {
                title: "Breaking Bad".into(),
                ..SeriesInput::default()
            },
            created_at: now,
            updated_at: now,
        });
        assert!(!series.is_empty());
    }

    /// The images of games are written as they always were, so that older backups still read.
    #[test]
    fn an_image_says_what_it_is_of_by_the_name_of_its_id() {
        let written = |id: &str| {
            format!(
                r#"{{"id":1,"{id}":7,"hash":"a","format":"png","added_at":"2026-12-21T00:00:00Z"}}"#
            )
        };
        for (id, owner) in [
            ("game_id", GalleryOwner::Game(7)),
            ("anime_id", GalleryOwner::Anime(7)),
            ("manga_id", GalleryOwner::Manga(7)),
            ("comic_id", GalleryOwner::Comic(7)),
            ("film_id", GalleryOwner::Film(7)),
            ("series_id", GalleryOwner::Series(7)),
        ] {
            let image: GalleryImage = serde_json::from_str(&written(id)).unwrap();
            assert_eq!(image.owner, owner);
            assert_eq!(serde_json::to_value(&image).unwrap()[id], 7);
        }
        assert!(serde_json::from_str::<GalleryImage>(&written("book_id")).is_err());
    }

    #[test]
    fn a_light_novel_is_counted_by_volume_only_when_its_chapters_are_unknown() {
        let novel = MangaInput {
            format: Some(MangaFormat::Novel),
            volumes: Some(12),
            ..MangaInput::default()
        };
        assert!(novel.counts_volumes());
        assert_eq!(novel.total(), Some(12));
        let with_chapters = MangaInput {
            chapters: Some(80),
            ..novel.clone()
        };
        assert!(!with_chapters.counts_volumes());
        assert_eq!(with_chapters.total(), Some(80));
        let manga = MangaInput {
            format: Some(MangaFormat::Manga),
            ..novel
        };
        assert_eq!(manga.total(), None);
    }

    #[test]
    fn a_comic_has_no_total_while_more_issues_are_coming() {
        let ongoing = ComicInput {
            issues: Some(15),
            is_ongoing: true,
            ..ComicInput::default()
        };
        assert_eq!(ongoing.total(), None);
        let ended = ComicInput {
            is_ongoing: false,
            ..ongoing
        };
        assert_eq!(ended.total(), Some(15));
    }

    #[test]
    fn a_series_says_which_season_an_episode_is_of() {
        let series = SeriesInput {
            episodes: Some(20),
            seasons: vec![7, 13],
            ..SeriesInput::default()
        };
        assert_eq!(series.total(), Some(20));
        for (episode, place) in [
            (0, None),
            (1, Some((1, 1))),
            (7, Some((1, 7))),
            (8, Some((2, 1))),
            (20, Some((2, 13))),
            (21, None),
        ] {
            assert_eq!(series.place_of(episode), place, "{episode}");
        }
        let ongoing = SeriesInput {
            is_ongoing: true,
            ..series
        };
        assert_eq!(ongoing.total(), None);
    }

    #[test]
    fn status_round_trips_through_its_database_name() {
        for status in GameStatus::ALL {
            assert_eq!(GameStatus::parse(status.as_str()), Some(status));
            let json = serde_json::to_string(&status).unwrap();
            assert_eq!(json, format!("\"{}\"", status.as_str()));
        }
        assert_eq!(GameStatus::parse("finished"), None);
    }

    #[test]
    fn a_release_in_a_period_is_coming_until_the_period_ends() {
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        let quarter = Release::within(day("2027-05-20"), DatePrecision::Quarter);
        assert_eq!(quarter.date, Some(day("2027-04-01")));
        assert_eq!(quarter.last_day(), Some(day("2027-06-30")));
        assert!(quarter.is_upcoming(day("2027-06-30")));
        assert!(!quarter.is_upcoming(day("2027-07-01")));

        let year = Release::within(day("2027-12-31"), DatePrecision::Year);
        assert_eq!(year.date, Some(day("2027-01-01")));
        assert_eq!(year.last_day(), Some(day("2027-12-31")));

        let month = Release::within(day("2027-02-14"), DatePrecision::Month);
        assert_eq!(month.last_day(), Some(day("2027-02-28")));

        assert!(Release::on(day("2026-12-13")).is_upcoming(day("2026-12-13")));
        assert!(!Release::on(day("2026-12-12")).is_upcoming(day("2026-12-13")));
        assert!(Release::coming().is_upcoming(day("2030-01-01")));
    }

    #[test]
    fn applying_metadata_keeps_user_fields() {
        let mut input = GameInput {
            title: "My title".into(),
            notes: "note".into(),
            summary: Some("old".into()),
            ..Default::default()
        };
        let result = SearchResult {
            provider: Provider::Steam,
            external_id: "42".into(),
            title: "Provider title".into(),
            alternative_titles: vec![],
            cover_url: Some("cover".into()),
            cover_explicit: true,
            hero_url: None,
            summary: None,
            release_date: None,
            developer: Some("Dev".into()),
            genres: vec![],
            platforms: vec![],
        };
        result.apply_to(&mut input);
        assert_eq!(input.title, "My title");
        assert_eq!(input.notes, "note");
        assert_eq!(input.summary.as_deref(), Some("old"));
        assert_eq!(input.steam_app_id, Some(42));
        assert!(input.cover_explicit);
    }
}
