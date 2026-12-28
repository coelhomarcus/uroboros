//! Clients for third-party services: of games, AniList and MyAnimeList for anime and manga, Comic
//! Vine for comics, and TMDB for films and series.

mod anilist;
mod comicvine;
mod deepl;
mod gametdb;
mod health;
mod hltb;
mod igdb;
mod kitsu;
mod launchbox;
mod mal;
mod patience;
mod playstation;
mod rawg;
mod steam;
mod steamgriddb;
mod tmdb;
mod vndb;

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use futures_util::StreamExt as _;
use reqwest::{Client, RequestBuilder, Response, StatusCode, redirect};
use serde::de::DeserializeOwned;
use tokio::sync::Mutex;
use uroboros_shared::{
    AccountFriends, AccountList, AccountProfile, AchievementReport, AchievementSet, AnimeOutlook,
    AnimeResult, Artwork, ArtworkGame, ArtworkKind, ArtworkSource, BoxArt, ComicResult, FilmResult,
    FoundOffer, FriendOwner, FriendsProblem, IntegrationStatus, MalStats, MangaResult, MediaArt,
    MediaArtSource, MediaKind, MediaPicture, MediaSource, NewsItem, PageArt, Platform,
    PlatformGame, PlayStationOffer, Provider, RelatedWork, SearchResult, SeriesResult, Service,
    ServiceHealth, Showcase, StorePrice, TimeToBeat,
};

use crate::{
    config::Credentials,
    error::{Error, Result},
};

pub use anilist::AnimeIds;
pub use health::Health;
pub use hltb::HltbGame;
pub use launchbox::{BoxedGame, Sides};

/// Additional editions are kept separate from the local index.
pub fn box_source(art: &BoxArt) -> Option<&'static str> {
    art.front
        .url
        .starts_with("https://art.gametdb.com/")
        .then_some("GameTDB")
}

/// A duration in whole seconds. Providers report a missing one as zero or less.
fn seconds<T: TryInto<u32>>(value: Option<T>) -> Option<u32> {
    value
        .and_then(|value| value.try_into().ok())
        .filter(|seconds| *seconds > 0)
}

/// Who an account is: its name and picture, as the provider shows them.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub name: String,
    pub avatar_url: Option<String>,
}

/// How long a full set of account profiles is kept.
const PROFILE_LIFETIME: Duration = Duration::from_secs(6 * 60 * 60);

/// How long what the friends are doing is kept. The app asks every minute.
const FRIENDS_LIFETIME: Duration = Duration::from_secs(50);
/// A private list or an expired sign-in does not fix itself in a minute.
const FRIENDS_RETRY: Duration = Duration::from_secs(5 * 60);

/// Base URLs, replaced by a mock server in tests.
#[derive(Clone)]
pub struct Endpoints {
    pub igdb: String,
    pub twitch: String,
    pub vndb: String,
    pub steam_store: String,
    /// The site itself, for what the API does not give, such as the news.
    pub steam_site: String,
    /// The files of the store: covers, banners and logos.
    pub steam_files: String,
    pub steam_api: String,
    pub psn_auth: String,
    pub psn_api: String,
    /// Says which account the PlayStation sign-in belongs to.
    pub psn_account: String,
    pub psn_store: String,
    pub steamgriddb: String,
    pub rawg: String,
    pub hltb: String,
    pub gametdb: String,
    pub gametdb_art: String,
    pub launchbox: String,
    pub anilist: String,
    pub mal: String,
    pub kitsu: String,
    pub comicvine: String,
    pub tmdb: String,
    /// `None` lets the DeepL key pick between the free and the paid API.
    pub deepl: Option<String>,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            igdb: "https://api.igdb.com/v4".into(),
            twitch: "https://id.twitch.tv/oauth2".into(),
            vndb: "https://api.vndb.org/kana".into(),
            steam_store: "https://store.steampowered.com/api".into(),
            steam_site: "https://store.steampowered.com".into(),
            steam_files: steam::ASSET_BASE.into(),
            steam_api: "https://api.steampowered.com".into(),
            psn_auth: "https://ca.account.sony.com/api/authz/v3/oauth".into(),
            psn_api: "https://m.np.playstation.com/api".into(),
            psn_account: "https://dms.api.playstation.com/api".into(),
            psn_store: "https://web.np.playstation.com/api/graphql/v1".into(),
            steamgriddb: "https://www.steamgriddb.com/api/v2".into(),
            rawg: "https://api.rawg.io/api".into(),
            hltb: "https://howlongtobeat.com".into(),
            gametdb: "https://www.gametdb.com".into(),
            gametdb_art: "https://art.gametdb.com".into(),
            launchbox: "https://gamesdb.launchbox-app.com".into(),
            anilist: "https://graphql.anilist.co".into(),
            mal: "https://api.myanimelist.net/v2".into(),
            kitsu: "https://kitsu.io/api/edge".into(),
            comicvine: "https://comicvine.gamespot.com/api".into(),
            tmdb: "https://api.themoviedb.org/3".into(),
            deepl: None,
        }
    }
}

impl Endpoints {
    /// Points every provider at one server, under a path per provider.
    pub fn all_at(base: &str) -> Self {
        Self {
            igdb: format!("{base}/igdb"),
            twitch: format!("{base}/twitch"),
            vndb: format!("{base}/vndb"),
            steam_store: format!("{base}/steam_store"),
            steam_site: format!("{base}/steam_site"),
            steam_files: format!("{base}/steam_files"),
            steam_api: format!("{base}/steam_api"),
            psn_auth: format!("{base}/psn_auth"),
            psn_api: format!("{base}/psn_api"),
            psn_account: format!("{base}/psn_account"),
            psn_store: format!("{base}/psn_store"),
            steamgriddb: format!("{base}/steamgriddb"),
            rawg: format!("{base}/rawg"),
            hltb: format!("{base}/hltb"),
            gametdb: format!("{base}/gametdb"),
            gametdb_art: format!("{base}/gametdb-art"),
            launchbox: format!("{base}/launchbox"),
            anilist: format!("{base}/anilist"),
            mal: format!("{base}/mal"),
            kitsu: format!("{base}/kitsu"),
            comicvine: format!("{base}/comicvine"),
            tmdb: format!("{base}/tmdb"),
            deepl: Some(format!("{base}/deepl")),
        }
    }
}

/// What [`Integrations::page_art`] found, and whether everyone who could have it answered.
pub struct FoundArt {
    pub art: PageArt,
    pub is_whole: bool,
}

/// What a sync found.
pub struct AccountGames {
    pub games: Vec<PlatformGame>,
    /// Ids still on the wishlist whose details the store did not give.
    pub unread_wishes: Vec<String>,
    /// Set when only the wishlist failed, which is no reason to lose the rest.
    pub wishlist_error: Option<String>,
    /// Set when only the games lent by the Steam family failed.
    pub family_error: Option<String>,
}

impl From<Vec<PlatformGame>> for AccountGames {
    fn from(games: Vec<PlatformGame>) -> Self {
        Self {
            games,
            unread_wishes: vec![],
            wishlist_error: None,
            family_error: None,
        }
    }
}

/// A page about a game, by its id at the provider.
pub enum ShowcaseSource {
    Steam(i64),
    Vndb(String),
    Igdb(i64),
    /// By store id, as the wishlist gives it.
    Playstation(String),
}

pub struct Integrations {
    igdb: igdb::Igdb,
    vndb: vndb::Vndb,
    steam: steam::Steam,
    playstation: playstation::PlayStation,
    steamgriddb: steamgriddb::SteamGridDb,
    rawg: rawg::Rawg,
    hltb: hltb::Hltb,
    gametdb: gametdb::GameTdb,
    launchbox: launchbox::LaunchBox,
    anilist: anilist::AniList,
    mal: mal::Mal,
    kitsu: kitsu::Kitsu,
    comicvine: comicvine::ComicVine,
    tmdb: tmdb::Tmdb,
    deepl: deepl::DeepL,
    /// Profiles change rarely, and the PlayStation one costs a sign-in.
    profiles: Mutex<Option<(Instant, Vec<AccountProfile>)>>,
    friends: Mutex<HashMap<Platform, (Instant, AccountFriends)>>,
    health: Health,
}

impl Integrations {
    pub fn new(credentials: Credentials, endpoints: Endpoints) -> Result<Self> {
        let builder = || {
            Client::builder()
                .timeout(Duration::from_secs(20))
                .user_agent(concat!("uroboros/", env!("CARGO_PKG_VERSION")))
        };
        let http = builder().build().map_err(|e| Error::http("HTTP", e))?;
        // The PSN sign-in answers with a redirect to an app URL that must be read, not followed.
        let no_redirect = builder()
            .redirect(redirect::Policy::none())
            .build()
            .map_err(|e| Error::http("HTTP", e))?;
        Ok(Self {
            igdb: igdb::Igdb::new(
                http.clone(),
                endpoints.igdb,
                endpoints.twitch,
                credentials.igdb,
            ),
            vndb: vndb::Vndb::new(http.clone(), endpoints.vndb, credentials.vndb),
            steam: steam::Steam::new(
                http.clone(),
                endpoints.steam_store,
                endpoints.steam_site,
                endpoints.steam_files,
                endpoints.steam_api,
                credentials.steam,
                credentials.steam_country.unwrap_or_else(|| "br".into()),
            ),
            playstation: playstation::PlayStation::new(
                no_redirect,
                endpoints.psn_auth,
                endpoints.psn_api,
                endpoints.psn_account,
                endpoints.psn_store,
                credentials.playstation,
            ),
            steamgriddb: steamgriddb::SteamGridDb::new(
                http.clone(),
                endpoints.steamgriddb,
                credentials.steamgriddb_key,
            ),
            rawg: rawg::Rawg::new(http.clone(), endpoints.rawg, credentials.rawg_key),
            hltb: hltb::Hltb::new(http.clone(), endpoints.hltb),
            gametdb: gametdb::GameTdb::new(http.clone(), endpoints.gametdb, endpoints.gametdb_art),
            launchbox: launchbox::LaunchBox::new(http.clone(), endpoints.launchbox),
            anilist: anilist::AniList::new(http.clone(), endpoints.anilist),
            mal: mal::Mal::new(http.clone(), endpoints.mal, credentials.mal_client_id),
            kitsu: kitsu::Kitsu::new(http.clone(), endpoints.kitsu),
            comicvine: comicvine::ComicVine::new(
                http.clone(),
                endpoints.comicvine,
                credentials.comicvine_key,
            ),
            tmdb: tmdb::Tmdb::new(http.clone(), endpoints.tmdb, credentials.tmdb_key),
            deepl: deepl::DeepL::new(http, endpoints.deepl, credentials.deepl_key),
            profiles: Mutex::new(None),
            friends: Mutex::default(),
            health: Health::default(),
        })
    }

    /// Keeps how the services answer in `health`, which the clients made before kept theirs in.
    pub fn with_health(mut self, health: Health) -> Self {
        self.health = health;
        self
    }

    /// How each service answered since the app opened.
    pub fn health(&self) -> Vec<ServiceHealth> {
        self.health.all()
    }

    /// Keeps how a call to `service` went, and hands its result on.
    fn noted<T>(&self, service: Service, result: Result<T>) -> Result<T> {
        self.health.note(service, &result);
        result
    }

    /// Asks `service` for something small that only works when its credentials do, and when the
    /// service itself still answers as it did: a search for a game every one of them has finds it.
    pub async fn check(&self, service: Service) -> Result<()> {
        /// Known to every service that is asked for it.
        const GAME: &str = "Portal 2";
        const ANIME: &str = "Cowboy Bebop";
        fn found<T>(name: &'static str, results: Vec<T>) -> Result<()> {
            match results.is_empty() {
                true => Err(Error::upstream(name, "found nothing for a known title")),
                false => Ok(()),
            }
        }
        let result = match service {
            Service::Igdb => self.igdb.search(GAME).await.and_then(|r| found("IGDB", r)),
            Service::Vndb => self.vndb.account_games().await.map(drop),
            Service::Steam => self.steam.profile().await.map(drop),
            Service::Playstation => self.playstation.profile().await.map(drop),
            Service::Steamgriddb => {
                (self.steamgriddb.games(GAME).await).and_then(|r| found("SteamGridDB", r))
            }
            Service::Rawg => self.rawg.games(GAME).await.and_then(|r| found("RAWG", r)),
            Service::Hltb => (self.hltb.search(GAME).await).and_then(|r| found("HowLongToBeat", r)),
            Service::Deepl => self.deepl.translate("Hello").await.map(drop),
            Service::Anilist => (self.anilist.search(ANIME, patience::PATIENCE).await)
                .and_then(|r| found("AniList", r)),
            Service::Mal => {
                (self.mal.search_anime(ANIME).await).and_then(|r| found("MyAnimeList", r))
            }
            Service::ComicVine => {
                (self.comicvine.search("Batman").await).and_then(|r| found("Comic Vine", r))
            }
            Service::Tmdb => {
                (self.tmdb.search_films("Matrix").await).and_then(|r| found("TMDB", r))
            }
            // Cowboy Bebop, by its id on MyAnimeList.
            Service::Kitsu => {
                (self.kitsu.art(MediaKind::Anime, Some(1), None).await).and_then(|art| {
                    match art.and_then(|art| art.poster) {
                        Some(_) => Ok(()),
                        None => Err(Error::upstream("Kitsu", "found nothing for a known title")),
                    }
                })
            }
        };
        self.noted(service, result)
    }

    pub fn status(&self) -> IntegrationStatus {
        IntegrationStatus {
            igdb: self.igdb.is_configured(),
            vndb: self.vndb.has_account(),
            steam: self.steam.is_configured(),
            playstation: self.playstation.is_configured(),
            playstation_expired: self.playstation.is_refused(),
            steamgriddb: self.steamgriddb.is_configured(),
            rawg: self.rawg.is_configured(),
            deepl: self.deepl.is_configured(),
            mal: self.mal.is_configured(),
            comicvine: self.comicvine.is_configured(),
            tmdb: self.tmdb.is_configured(),
        }
    }

    /// Into Brazilian Portuguese.
    pub async fn translate(&self, text: &str) -> Result<String> {
        self.noted(Service::Deepl, self.deepl.translate(text).await)
    }

    pub async fn search(&self, provider: Provider, query: &str) -> Result<Vec<SearchResult>> {
        match provider {
            Provider::Igdb => self.noted(Service::Igdb, self.igdb.search(query).await),
            Provider::Vndb => self.vndb.search(query).await,
            Provider::Steam => self.steam.search(query).await,
        }
    }

    /// The anime of `source` that may be the one searched for. When AniList fails and MyAnimeList
    /// can be asked, it answers instead: each result says where it came from.
    pub async fn search_anime(&self, source: MediaSource, query: &str) -> Result<Vec<AnimeResult>> {
        match source {
            MediaSource::ComicVine | MediaSource::Tmdb => Ok(vec![]),
            MediaSource::Mal => self.noted(Service::Mal, self.mal.search_anime(query).await),
            MediaSource::Anilist => {
                match self.noted(
                    Service::Anilist,
                    self.anilist.search(query, self.patience_for(query)).await,
                ) {
                    Ok(mut found) => {
                        let covers = (found.iter_mut())
                            .filter_map(|anime| Some((anime.mal_id?, &mut anime.cover_url)))
                            .collect();
                        self.prefer_mal_covers(MediaKind::Anime, covers).await;
                        Ok(found)
                    }
                    Err(error) if self.falls_back(query) => {
                        tracing::warn!(%error, "AniList failed, searching MyAnimeList instead");
                        let mal = self.noted(Service::Mal, self.mal.search_anime(query).await);
                        mal.map_err(|mal| {
                            tracing::warn!(error = %mal, "MyAnimeList failed too");
                            error
                        })
                    }
                    found => found,
                }
            }
        }
    }

    /// What MyAnimeList says of one anime now.
    pub async fn mal_anime(&self, mal_id: i64) -> Result<Option<AnimeResult>> {
        self.noted(Service::Mal, self.mal.anime(mal_id).await)
    }

    /// How the users of MyAnimeList rate an anime or a manga.
    pub async fn mal_stats(&self, kind: MediaKind, mal_id: i64) -> Result<Option<MalStats>> {
        self.noted(Service::Mal, self.mal.stats(kind, mal_id).await)
    }

    /// Whether MyAnimeList can answer for AniList when it fails at `query`. One too short for it
    /// would only hide the failure of AniList behind no results.
    fn falls_back(&self, query: &str) -> bool {
        self.mal.is_configured() && mal::Mal::takes(query)
    }

    /// How long a search on AniList may wait to be tried again: not at all when MyAnimeList can answer
    /// in its place at once.
    fn patience_for(&self, query: &str) -> Duration {
        match self.falls_back(query) {
            true => Duration::ZERO,
            false => patience::PATIENCE,
        }
    }

    /// What is coming of each anime of `ids`, which are its id on AniList and on MyAnimeList: one
    /// is enough. Those AniList does not know are left out.
    pub async fn outlooks(&self, ids: &[AnimeIds]) -> Result<Vec<AnimeOutlook>> {
        self.noted(Service::Anilist, self.anilist.outlooks(ids).await)
    }

    /// What is tied to an anime or a manga, by its id on AniList, else on MyAnimeList.
    pub async fn relations(
        &self,
        kind: MediaKind,
        anilist_id: Option<i64>,
        mal_id: Option<i64>,
    ) -> Result<Vec<RelatedWork>> {
        let found = self.anilist.relations(kind, anilist_id, mal_id).await;
        self.noted(Service::Anilist, found)
    }

    /// What AniList says of one anime now, to bring one of the catalogue up to date.
    pub async fn anime(&self, anilist_id: i64) -> Result<Option<AnimeResult>> {
        let mut found = self.noted(Service::Anilist, self.anilist.anime(anilist_id).await)?;
        if let Some(anime) = found.as_mut()
            && let Some(mal_id) = anime.mal_id
        {
            let covers = vec![(mal_id, &mut anime.cover_url)];
            self.prefer_mal_covers(MediaKind::Anime, covers).await;
        }
        Ok(found)
    }

    /// The manga of `source`, light novels included, that may be the one searched for. MyAnimeList
    /// answers when AniList fails, as for the anime.
    pub async fn search_manga(&self, source: MediaSource, query: &str) -> Result<Vec<MangaResult>> {
        match source {
            MediaSource::ComicVine | MediaSource::Tmdb => Ok(vec![]),
            MediaSource::Mal => self.noted(Service::Mal, self.mal.search_manga(query).await),
            MediaSource::Anilist => {
                match self.noted(
                    Service::Anilist,
                    self.anilist
                        .search_manga(query, self.patience_for(query))
                        .await,
                ) {
                    Ok(mut found) => {
                        let covers = (found.iter_mut())
                            .filter_map(|manga| Some((manga.mal_id?, &mut manga.cover_url)))
                            .collect();
                        self.prefer_mal_covers(MediaKind::Manga, covers).await;
                        Ok(found)
                    }
                    Err(error) if self.falls_back(query) => {
                        tracing::warn!(%error, "AniList failed, searching MyAnimeList instead");
                        let mal = self.noted(Service::Mal, self.mal.search_manga(query).await);
                        mal.map_err(|mal| {
                            tracing::warn!(error = %mal, "MyAnimeList failed too");
                            error
                        })
                    }
                    found => found,
                }
            }
        }
    }

    /// What MyAnimeList says of one manga now.
    pub async fn mal_manga(&self, mal_id: i64) -> Result<Option<MangaResult>> {
        self.noted(Service::Mal, self.mal.manga(mal_id).await)
    }

    /// What AniList says of one manga now.
    pub async fn manga(&self, anilist_id: i64) -> Result<Option<MangaResult>> {
        let mut found = self.noted(Service::Anilist, self.anilist.manga(anilist_id).await)?;
        if let Some(manga) = found.as_mut()
            && let Some(mal_id) = manga.mal_id
        {
            let covers = vec![(mal_id, &mut manga.cover_url)];
            self.prefer_mal_covers(MediaKind::Manga, covers).await;
        }
        Ok(found)
    }

    /// The comics that may be the one searched for.
    pub async fn search_comics(&self, query: &str) -> Result<Vec<ComicResult>> {
        self.noted(Service::ComicVine, self.comicvine.search(query).await)
    }

    /// What Comic Vine says of one comic now.
    pub async fn comic(&self, comicvine_id: i64) -> Result<Option<ComicResult>> {
        self.noted(Service::ComicVine, self.comicvine.comic(comicvine_id).await)
    }

    /// The covers to choose from for a comic: its own and those of its issues. Comic Vine has no
    /// banners.
    pub async fn comic_art(&self, comicvine_id: i64) -> Result<MediaArt> {
        let covers = self.noted(
            Service::ComicVine,
            self.comicvine.covers(comicvine_id).await,
        )?;
        let covers = (covers.into_iter())
            .map(|url| MediaPicture {
                url,
                source: MediaArtSource::ComicVine,
            })
            .collect();
        Ok(MediaArt {
            covers,
            banners: vec![],
        })
    }

    /// The films that may be the one searched for.
    pub async fn search_films(&self, query: &str) -> Result<Vec<FilmResult>> {
        self.noted(Service::Tmdb, self.tmdb.search_films(query).await)
    }

    /// What TMDB says of one film now.
    pub async fn film(&self, tmdb_id: i64) -> Result<Option<FilmResult>> {
        self.noted(Service::Tmdb, self.tmdb.film(tmdb_id).await)
    }

    /// The series that may be the one searched for.
    pub async fn search_series(&self, query: &str) -> Result<Vec<SeriesResult>> {
        self.noted(Service::Tmdb, self.tmdb.search_series(query).await)
    }

    /// What TMDB says of one series now.
    pub async fn series(&self, tmdb_id: i64) -> Result<Option<SeriesResult>> {
        self.noted(Service::Tmdb, self.tmdb.series(tmdb_id).await)
    }

    /// The posters and the banners to choose from for a film or a series.
    pub async fn tmdb_art(&self, kind: MediaKind, tmdb_id: i64) -> Result<MediaArt> {
        self.noted(Service::Tmdb, self.tmdb.art(kind, tmdb_id).await)
    }

    /// The covers and banners the sites have of an anime or a manga of these ids: MyAnimeList's
    /// first, as they were published, then Kitsu's, then AniList's. A site that fails leaves its own
    /// out, and says so in its health.
    pub async fn media_art(
        &self,
        kind: MediaKind,
        anilist_id: Option<i64>,
        mal_id: Option<i64>,
    ) -> MediaArt {
        let anilist = async {
            let id = anilist_id?;
            let found = match kind {
                MediaKind::Anime => (self.anilist.anime(id).await)
                    .map(|found| found.map(|anime| (anime.cover_url, anime.banner_url))),
                MediaKind::Manga => (self.anilist.manga(id).await)
                    .map(|found| found.map(|manga| (manga.cover_url, manga.banner_url))),
                // AniList has none: see `comic_art` and `tmdb_art`.
                MediaKind::Comic | MediaKind::Film | MediaKind::Series => return None,
            };
            self.noted(Service::Anilist, found)
                .inspect_err(|error| tracing::warn!(%error, "no art from AniList"))
                .ok()
                .flatten()
        };
        let mal = async {
            let id = mal_id.filter(|_| self.mal.is_configured())?;
            self.noted(Service::Mal, self.mal.pictures(kind, id).await)
                .inspect_err(|error| tracing::warn!(%error, "no pictures from MyAnimeList"))
                .ok()
        };
        let kitsu = async {
            let found = self.kitsu.art(kind, mal_id, anilist_id).await;
            self.noted(Service::Kitsu, found)
                .inspect_err(|error| tracing::warn!(%error, "no art from Kitsu"))
                .ok()
                .flatten()
        };
        let (anilist, mal, kitsu) = tokio::join!(anilist, mal, kitsu);
        let (anilist_cover, anilist_banner) = anilist.unwrap_or_default();
        let kitsu = kitsu.unwrap_or_default();
        let picture = |source| move |url| MediaPicture { url, source };
        let covers = (mal.unwrap_or_default().into_iter())
            .map(picture(MediaArtSource::Mal))
            .chain(kitsu.poster.map(picture(MediaArtSource::Kitsu)))
            .chain(anilist_cover.map(picture(MediaArtSource::Anilist)))
            .collect();
        let banners = (anilist_banner
            .map(picture(MediaArtSource::Anilist))
            .into_iter())
        .chain(kitsu.banner.map(picture(MediaArtSource::Kitsu)))
        .collect();
        MediaArt { covers, banners }
    }

    /// The cover MyAnimeList has of an anime or a manga, for one of the catalogue to switch to.
    pub async fn mal_cover(&self, kind: MediaKind, mal_id: i64) -> Result<Option<String>> {
        self.noted(Service::Mal, self.mal.cover(kind, mal_id).await)
    }

    /// Whether MyAnimeList can be asked, which takes its Client ID.
    pub fn has_mal(&self) -> bool {
        self.mal.is_configured()
    }

    /// AniList crops and tints the covers its own way; MyAnimeList has them as they were published.
    /// With a Client ID of MyAnimeList, its cover stands in for AniList's wherever it has one, each
    /// `(MyAnimeList id, cover)`. AniList's stays where MyAnimeList has none or does not answer.
    async fn prefer_mal_covers(&self, kind: MediaKind, covers: Vec<(i64, &mut Option<String>)>) {
        /// Asked at once, so that a page of results comes in the time of a few requests.
        const AT_ONCE: usize = 6;
        if !self.mal.is_configured() || covers.is_empty() {
            return;
        }
        let ids: Vec<i64> = covers.iter().map(|(id, _)| *id).collect();
        let found: Vec<Result<Option<String>>> = futures_util::stream::iter(ids)
            .map(|id| async move { self.noted(Service::Mal, self.mal.cover(kind, id).await) })
            .buffered(AT_ONCE)
            .collect()
            .await;
        for ((id, cover), found) in covers.into_iter().zip(found) {
            match found {
                Ok(Some(url)) => *cover = Some(url),
                Ok(None) => {}
                Err(error) => tracing::warn!(%error, mal_id = id, "no cover from MyAnimeList"),
            }
        }
    }

    /// Everything the account reports, wishlist included.
    pub async fn account_games(&self, platform: Platform) -> Result<AccountGames> {
        let (service, games) = match platform {
            Platform::Steam => (Service::Steam, self.steam.account_games().await),
            Platform::Playstation => (Service::Playstation, self.playstation.account_games().await),
            Platform::Vndb => (
                Service::Vndb,
                self.vndb.account_games().await.map(AccountGames::from),
            ),
        };
        self.noted(service, games)
    }

    /// Games of an image source that may be the one searched for.
    pub async fn artwork_games(
        &self,
        source: ArtworkSource,
        title: &str,
    ) -> Result<Vec<ArtworkGame>> {
        match source {
            ArtworkSource::Steamgriddb => {
                self.noted(Service::Steamgriddb, self.steamgriddb.games(title).await)
            }
            ArtworkSource::Rawg => self.noted(Service::Rawg, self.rawg.games(title).await),
        }
    }

    /// Images of `game`, an id of `source`. Without one, of the first game found.
    pub async fn artwork(
        &self,
        source: ArtworkSource,
        kind: ArtworkKind,
        game: Option<i64>,
        title: &str,
        steam_app_id: Option<i64>,
    ) -> Result<Vec<Artwork>> {
        if source == ArtworkSource::Steamgriddb {
            let found = (self.steamgriddb)
                .artwork(kind, game, title, steam_app_id)
                .await;
            return self.noted(Service::Steamgriddb, found);
        }
        let game = match game {
            Some(id) => Some(id),
            None => (self.noted(Service::Rawg, self.rawg.games(title).await)?)
                .first()
                .map(|game| game.id),
        };
        match game {
            Some(id) => self.noted(Service::Rawg, self.rawg.artwork(kind, id).await),
            None => Ok(vec![]),
        }
    }

    /// What to draw the top of the page of a game with: what Steam made for its own library, and from
    /// SteamGridDB what is missing.
    pub async fn page_art(&self, title: &str, steam_app_id: Option<i64>) -> FoundArt {
        let mut found = FoundArt {
            art: PageArt::default(),
            is_whole: true,
        };
        if let Some(app_id) = steam_app_id {
            match self.steam.library_art(app_id).await {
                Ok(art) => found.art = art,
                Err(error) => {
                    tracing::warn!(%error, app_id, "no library art from Steam");
                    found.is_whole = false;
                }
            }
        }
        if found.art.logo_url.is_some() && found.art.hero_url.is_some() {
            return found;
        }
        let art = self.steamgriddb.page_art(title, steam_app_id).await;
        match self.noted(Service::Steamgriddb, art) {
            Ok(art) => {
                found.art.logo_url = found.art.logo_url.or(art.logo_url);
                found.art.hero_url = found.art.hero_url.or(art.hero_url);
            }
            Err(error) => {
                // Without its key too: one typed later should count at once.
                if !matches!(error, Error::NotConfigured(_)) {
                    tracing::warn!(%error, title, "no page art from SteamGridDB");
                }
                found.is_whole = false;
            }
        }
        found
    }

    /// The icon of a game, from SteamGridDB.
    pub async fn game_icon(
        &self,
        title: &str,
        steam_app_id: Option<i64>,
    ) -> Result<Option<String>> {
        let icon = self.steamgriddb.icon(title, steam_app_id).await;
        self.noted(Service::Steamgriddb, icon)
    }

    /// The boxes a visual novel was sold in, the best first.
    pub async fn novel_boxes(&self, novel: &str) -> Result<Vec<BoxArt>> {
        self.vndb.boxes(novel).await
    }

    /// A failed GameTDB lookup never blocks the local editions.
    pub(crate) async fn additional_boxes(&self, title: &str, system: &str) -> Vec<BoxArt> {
        self.gametdb
            .boxes(title, system)
            .await
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "additional box art unavailable");
                Vec::new()
            })
    }

    /// Every game LaunchBox has the box of. A large download, which takes a while to read.
    pub async fn boxed_games(
        &self,
        progress: impl FnMut(crate::sync::BoxPhase),
    ) -> Result<Vec<BoxedGame>> {
        self.launchbox.boxed_games(progress).await
    }

    /// What the developer of a Steam game announced lately.
    pub async fn steam_news(&self, app_id: i64) -> Result<Vec<NewsItem>> {
        self.steam.news(app_id).await
    }

    /// Metadata for a known Steam app.
    pub async fn steam_app(&self, app_id: i64) -> Result<Option<SearchResult>> {
        Ok(self.steam.details(&[app_id]).await?.into_iter().next())
    }

    /// What IGDB players report for a game, or `None` when nobody did.
    pub async fn igdb_time_to_beat(&self, igdb_id: i64) -> Result<Option<TimeToBeat>> {
        self.noted(Service::Igdb, self.igdb.time_to_beat(igdb_id).await)
    }

    /// The IGDB game of each Steam app IGDB knows.
    pub async fn igdb_games_of_steam_apps(&self, app_ids: &[i64]) -> Result<HashMap<i64, i64>> {
        self.noted(Service::Igdb, self.igdb.games_of_steam_apps(app_ids).await)
    }

    /// Games of IGDB by id.
    pub async fn igdb_games(&self, ids: &[i64]) -> Result<Vec<SearchResult>> {
        self.noted(Service::Igdb, self.igdb.details(ids).await)
    }

    /// Games of HowLongToBeat that may be the one searched for, with their times.
    pub async fn search_hltb(&self, query: &str) -> Result<Vec<HltbGame>> {
        self.noted(Service::Hltb, self.hltb.search(query).await)
    }

    /// Name and avatar of each configured account that has them. An account that fails is left
    /// out and asked again next time; a full answer is kept for a while.
    pub async fn profiles(&self) -> Vec<AccountProfile> {
        let mut cached = self.profiles.lock().await;
        if let Some((fetched, profiles)) = cached.as_ref()
            && fetched.elapsed() < PROFILE_LIFETIME
        {
            return profiles.clone();
        }
        let (steam, playstation, vndb) = tokio::join!(
            async {
                match self.steam.is_configured() {
                    true => Some(self.steam.profile().await),
                    false => None,
                }
            },
            async {
                match self.playstation.is_configured() {
                    true => Some(self.playstation.profile().await),
                    false => None,
                }
            },
            async {
                match self.vndb.has_account() {
                    true => Some(self.vndb.profile().await),
                    false => None,
                }
            },
        );
        let mut profiles = Vec::new();
        let mut complete = true;
        for (platform, result) in [
            (Platform::Steam, steam),
            (Platform::Playstation, playstation),
            (Platform::Vndb, vndb),
        ] {
            let Some(result) = result else { continue };
            match result {
                Ok(profile) => profiles.push(AccountProfile {
                    platform,
                    name: profile.name,
                    avatar_url: profile.avatar_url,
                }),
                Err(error) => {
                    complete = false;
                    tracing::warn!(%error, "could not read an account profile");
                }
            }
        }
        if complete {
            *cached = Some((Instant::now(), profiles.clone()));
        }
        profiles
    }

    /// What the friends on each configured account are doing. An account that fails says why, and
    /// the other is still read.
    pub async fn friends(&self) -> Vec<AccountFriends> {
        let mut cached = self.friends.lock().await;
        let is_due = |platform| {
            cached.get(&platform).is_none_or(|(since, account)| {
                let lifetime = match account.problem {
                    Some(FriendsProblem::PrivateList | FriendsProblem::Expired) => FRIENDS_RETRY,
                    Some(FriendsProblem::Failed(_)) | None => FRIENDS_LIFETIME,
                };
                since.elapsed() >= lifetime
            })
        };
        let read_steam = self.steam.is_configured() && is_due(Platform::Steam);
        let read_playstation = self.playstation.is_configured() && is_due(Platform::Playstation);
        let (steam, playstation) = tokio::join!(
            async {
                if !read_steam {
                    return None;
                }
                Some(match self.steam.friends().await {
                    Ok(Some(friends)) => Ok(friends),
                    Ok(None) => Err(FriendsProblem::PrivateList),
                    Err(error) => Err(FriendsProblem::Failed(error.to_string())),
                })
            },
            async {
                if !read_playstation {
                    return None;
                }
                Some(self.playstation.friends().await.map_err(|error| {
                    if self.playstation.is_refused() {
                        FriendsProblem::Expired
                    } else {
                        FriendsProblem::Failed(error.to_string())
                    }
                }))
            },
        );
        let found = [
            (Platform::Steam, steam),
            (Platform::Playstation, playstation),
        ];
        for (platform, result) in found {
            let Some(result) = result else { continue };
            let (friends, problem) = match result {
                Ok(friends) => (friends, None),
                Err(problem) => {
                    tracing::warn!(?platform, ?problem, "could not read the friends");
                    (vec![], Some(problem))
                }
            };
            let account = AccountFriends {
                platform,
                friends,
                problem,
            };
            cached.insert(platform, (Instant::now(), account));
        }
        [Platform::Steam, Platform::Playstation]
            .iter()
            .filter_map(|platform| Some(cached.get(platform)?.1.clone()))
            .collect()
    }

    /// The Steam friends who own an app and how long each played it. A private friend list gives
    /// none: the bar of friends already says why.
    pub async fn friends_owning(&self, app_id: i64) -> Result<Vec<FriendOwner>> {
        Ok(self.steam.friends_owning(app_id).await?.unwrap_or_default())
    }

    /// The PlayStation friends who played a title and how far they got.
    pub async fn friends_playing(&self, title_id: &str) -> Result<Vec<FriendOwner>> {
        self.playstation.friends_playing(title_id).await
    }

    /// Achievements and trophies of the account games linked to one catalogue game. An account
    /// that fails is reported and the others are still read.
    pub async fn achievements(&self, linked: &[PlatformGame]) -> AchievementReport {
        let mut report = AchievementReport::default();
        for game in linked {
            // A wished-for game has nothing unlocked, and PSN knows it only by its store id.
            if game.list == AccountList::Wishlist {
                continue;
            }
            let result = match game.platform {
                Platform::Steam => match game.external_id.parse() {
                    Ok(app_id) => self.steam.achievements(app_id).await,
                    Err(_) => continue,
                },
                Platform::Playstation => self.playstation.trophies(game).await,
                Platform::Vndb => continue,
            };
            match result {
                Ok(achievements) if achievements.is_empty() => {}
                Ok(achievements) => report.sets.push(AchievementSet {
                    platform: game.platform,
                    external_id: game.external_id.clone(),
                    name: game.name.clone(),
                    achievements,
                }),
                Err(error) => report.errors.push(error.to_string()),
            }
        }
        report
    }

    /// What Steam charges now for each app it sells.
    pub async fn steam_prices(&self, app_ids: &[i64]) -> Result<Vec<StorePrice>> {
        self.steam.prices(app_ids).await
    }

    pub async fn playstation_offers(
        &self,
        product_ids: &[String],
    ) -> Result<Vec<PlayStationOffer>> {
        self.playstation.offers(product_ids).await
    }

    pub async fn playstation_offers_by_title(&self, titles: &[String]) -> Result<Vec<FoundOffer>> {
        self.playstation.find_offers(titles).await
    }

    /// How a source presents a game, or `None` when it does not list it.
    pub async fn showcase(&self, source: &ShowcaseSource) -> Result<Option<Showcase>> {
        match source {
            ShowcaseSource::Steam(id) => self.steam.showcase(*id).await,
            ShowcaseSource::Vndb(id) => self.vndb.showcase(id).await,
            ShowcaseSource::Igdb(id) => self.igdb.showcase(*id).await,
            ShowcaseSource::Playstation(id) => self.playstation.showcase(id).await.map(Some),
        }
    }

    /// Metadata for a known visual novel.
    pub async fn visual_novel(&self, id: &str) -> Result<Option<SearchResult>> {
        self.vndb.details(id).await
    }
}

/// Sends a request and decodes a successful JSON reply.
async fn fetch_json<T: DeserializeOwned>(
    provider: &'static str,
    request: RequestBuilder,
) -> Result<T> {
    fetch_known(provider, request)
        .await?
        .ok_or_else(|| Error::upstream(provider, "HTTP 404 Not Found"))
}

/// Like [`fetch_json`], for what the provider may not know: it answers 404, which is `None`.
async fn fetch_known<T: DeserializeOwned>(
    provider: &'static str,
    request: RequestBuilder,
) -> Result<Option<T>> {
    fetch_within(provider, request, patience::PATIENCE).await
}

/// [`fetch_known`], waiting no longer than `patience` when the provider is asked too much.
async fn fetch_within<T: DeserializeOwned>(
    provider: &'static str,
    request: RequestBuilder,
    patience: Duration,
) -> Result<Option<T>> {
    let response = patience::send_within(request, patience)
        .await
        .map_err(|e| Error::http(provider, e))?;
    read_known(provider, response).await
}

async fn read_known<T: DeserializeOwned>(
    provider: &'static str,
    response: Response,
) -> Result<Option<T>> {
    let status = response.status();
    if status == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !status.is_success() {
        let hint = match status.as_u16() {
            401 | 403 => " (check the credentials in the settings)",
            429 => " (rate limited, try again in a minute)",
            // DeepL's own code for a monthly quota that is used up.
            456 => " (the quota for the month is used up)",
            _ => "",
        };
        return Err(Error::upstream(provider, format!("HTTP {status}{hint}")));
    }
    response
        .json()
        .await
        .map(Some)
        .map_err(|e| Error::http(provider, e))
}
