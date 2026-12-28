//! TMDB, The Movie Database, where the films and the series are looked up.
//! <https://developer.themoviedb.org/docs>
//!
//! It takes a key of the user, free for what is not commercial, and answers in Portuguese what
//! somebody translated. What nobody did is taken in English.

use chrono::NaiveDate;
use reqwest::{Client, RequestBuilder};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use uroboros_shared::{
    FilmResult, MediaArt, MediaArtSource, MediaKind, MediaPicture, SeriesResult,
};

use super::fetch_known;
use crate::error::{Error, Result};

const NAME: &str = "TMDB";
const LANGUAGE: &str = "pt-BR";
/// Of the posters to choose from: Portuguese, English, and those with nothing written.
const ART_LANGUAGES: &str = "pt,en,null";
const IMAGES: &str = "https://image.tmdb.org/t/p";
/// As large as a cover is ever shown, and as a banner is.
const POSTER: &str = "w780";
const BANNER: &str = "w1280";
/// Who is named as having made it, of those who did.
const MAKERS: usize = 3;
/// Of the posters and the banners offered: a famous film has hundreds.
const MOST_ART: usize = 40;
/// What is asked of a whole one beside what it always says.
const WHOLE: [(&str, &str); 2] = [
    ("language", LANGUAGE),
    ("append_to_response", "credits,translations"),
];
/// How a series that gets no more episodes is said to be.
const OVER: [&str; 2] = ["Ended", "Canceled"];

pub struct Tmdb {
    http: Client,
    api: String,
    key: Option<String>,
}

#[derive(Deserialize)]
struct Page {
    results: Vec<About>,
}

/// What a search and a page of one have in common. A film has a title, and a series a name.
#[derive(Deserialize)]
struct About {
    id: i64,
    #[serde(alias = "name")]
    title: Option<String>,
    #[serde(alias = "original_name")]
    original_title: Option<String>,
    #[serde(default, alias = "first_air_date", deserialize_with = "date")]
    release_date: Option<NaiveDate>,
    overview: Option<String>,
    poster_path: Option<String>,
    backdrop_path: Option<String>,
    #[serde(default)]
    adult: bool,
}

#[derive(Deserialize)]
struct WholeFilm {
    #[serde(flatten)]
    about: About,
    #[serde(default)]
    genres: Vec<Named>,
    runtime: Option<u32>,
    #[serde(default)]
    production_companies: Vec<Named>,
    credits: Option<Credits>,
    translations: Option<Translations>,
}

#[derive(Deserialize)]
struct WholeSeries {
    #[serde(flatten)]
    about: About,
    #[serde(default)]
    genres: Vec<Named>,
    #[serde(default)]
    status: String,
    #[serde(default)]
    episode_run_time: Vec<u32>,
    #[serde(default)]
    networks: Vec<Named>,
    #[serde(default)]
    created_by: Vec<Named>,
    number_of_episodes: Option<u32>,
    #[serde(default)]
    seasons: Vec<Season>,
    last_episode_to_air: Option<Episode>,
    translations: Option<Translations>,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct Season {
    season_number: u32,
    #[serde(default)]
    episode_count: u32,
}

#[derive(Deserialize)]
struct Episode {
    season_number: u32,
    episode_number: u32,
    runtime: Option<u32>,
}

#[derive(Deserialize)]
struct Credits {
    #[serde(default)]
    crew: Vec<Crew>,
}

#[derive(Deserialize)]
struct Crew {
    name: String,
    #[serde(default)]
    job: String,
}

#[derive(Deserialize)]
struct Translations {
    #[serde(default)]
    translations: Vec<Translation>,
}

#[derive(Deserialize)]
struct Translation {
    iso_639_1: String,
    data: Translated,
}

#[derive(Deserialize)]
struct Translated {
    overview: Option<String>,
}

#[derive(Deserialize)]
struct Images {
    #[serde(default)]
    posters: Vec<Picture>,
    #[serde(default)]
    backdrops: Vec<Picture>,
}

#[derive(Deserialize)]
struct Picture {
    file_path: String,
}

fn image(size: &str, path: &str) -> String {
    format!("{IMAGES}/{size}{path}")
}

/// Empty of what has no date yet.
fn date<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<NaiveDate>, D::Error> {
    let text = Option::<String>::deserialize(deserializer)?;
    Ok(text.and_then(|text| text.parse().ok()))
}

fn written(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.trim().is_empty())
}

fn line(names: impl Iterator<Item = String>) -> Option<String> {
    let mut all: Vec<String> = Vec::new();
    for name in names {
        if !all.contains(&name) {
            all.push(name);
        }
    }
    all.truncate(MAKERS);
    (!all.is_empty()).then(|| all.join(", "))
}

impl Tmdb {
    pub fn new(http: Client, api: String, key: Option<String>) -> Self {
        Self { http, api, key }
    }

    pub fn is_configured(&self) -> bool {
        self.key.is_some()
    }

    /// The films that may be the one searched for, as TMDB orders them.
    pub async fn search_films(&self, query: &str) -> Result<Vec<FilmResult>> {
        let found = self.search("search/movie", query).await?;
        Ok(found.into_iter().filter_map(About::into_film).collect())
    }

    /// The series that may be the one searched for, as TMDB orders them.
    pub async fn search_series(&self, query: &str) -> Result<Vec<SeriesResult>> {
        let found = self.search("search/tv", query).await?;
        Ok(found.into_iter().filter_map(About::into_series).collect())
    }

    async fn search(&self, path: &str, query: &str) -> Result<Vec<About>> {
        let params = [("query", query), ("language", LANGUAGE)];
        let page: Option<Page> = self.get(path, &params).await?;
        Ok(page.map(|page| page.results).unwrap_or_default())
    }

    /// A film by its id. `None` when TMDB has none.
    pub async fn film(&self, id: i64) -> Result<Option<FilmResult>> {
        let whole: Option<WholeFilm> = self.get(&format!("movie/{id}"), &WHOLE).await?;
        Ok(whole.and_then(WholeFilm::into_film))
    }

    /// A series by its id, which may be that of a film too. `None` when TMDB has none.
    pub async fn series(&self, id: i64) -> Result<Option<SeriesResult>> {
        let whole: Option<WholeSeries> = self.get(&format!("tv/{id}"), &WHOLE).await?;
        Ok(whole.and_then(WholeSeries::into_series))
    }

    /// The posters and the banners of a film or a series, the best voted first, as TMDB orders them.
    pub async fn art(&self, kind: MediaKind, id: i64) -> Result<MediaArt> {
        let params = [("include_image_language", ART_LANGUAGES)];
        let path = match kind {
            MediaKind::Film => format!("movie/{id}/images"),
            MediaKind::Series => format!("tv/{id}/images"),
            MediaKind::Anime | MediaKind::Manga | MediaKind::Comic => {
                return Ok(MediaArt::default());
            }
        };
        let Some(images): Option<Images> = self.get(&path, &params).await? else {
            return Ok(MediaArt::default());
        };
        let pictures = |all: Vec<Picture>, size: &str| {
            (all.into_iter().take(MOST_ART))
                .map(|picture| MediaPicture {
                    url: image(size, &picture.file_path),
                    source: MediaArtSource::Tmdb,
                })
                .collect()
        };
        Ok(MediaArt {
            covers: pictures(images.posters, POSTER),
            banners: pictures(images.backdrops, BANNER),
        })
    }

    /// Asks for `path`. `None` when TMDB does not know it.
    async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        params: &[(&str, &str)],
    ) -> Result<Option<T>> {
        let key = self.key.as_deref().ok_or(Error::NotConfigured(NAME))?;
        let request = self.http.get(format!("{}/{path}", self.api)).query(params);
        fetch_known(NAME, signed(request, key)).await
    }
}

/// The page of the account shows a key and, beside it, an access token. Whoever copies either should
/// find that it works: only the token has dots, as every JWT.
fn signed(request: RequestBuilder, key: &str) -> RequestBuilder {
    match key.contains('.') {
        true => request.bearer_auth(key),
        false => request.query(&[("api_key", key)]),
    }
}

/// The description somebody wrote in English, for what nobody described in Portuguese.
fn in_english(translations: Option<Translations>) -> Option<String> {
    (translations?.translations.into_iter())
        .find(|one| one.iso_639_1 == "en")
        .and_then(|english| written(english.data.overview))
}

fn first(all: Vec<Named>) -> Option<String> {
    all.into_iter().next().map(|one| one.name)
}

impl About {
    /// Its name and the original one. `None` of what has no name, which nobody could tell from
    /// another.
    fn titles(&mut self) -> Option<(String, Option<String>)> {
        let title = written(self.title.take())?;
        // The same in most in English: saying it twice tells nothing.
        let original = written(self.original_title.take()).filter(|original| *original != title);
        Some((title, original))
    }

    fn into_film(mut self) -> Option<FilmResult> {
        let (title, title_original) = self.titles()?;
        Some(FilmResult {
            tmdb_id: self.id,
            title,
            title_original,
            released_on: self.release_date,
            summary: written(self.overview),
            cover_url: self.poster_path.map(|path| image(POSTER, &path)),
            cover_explicit: self.adult,
            banner_url: self.backdrop_path.map(|path| image(BANNER, &path)),
            ..FilmResult::default()
        })
    }

    fn into_series(mut self) -> Option<SeriesResult> {
        let (title, title_original) = self.titles()?;
        Some(SeriesResult {
            tmdb_id: self.id,
            title,
            title_original,
            released_on: self.release_date,
            summary: written(self.overview),
            cover_url: self.poster_path.map(|path| image(POSTER, &path)),
            cover_explicit: self.adult,
            banner_url: self.backdrop_path.map(|path| image(BANNER, &path)),
            ..SeriesResult::default()
        })
    }
}

impl WholeFilm {
    fn into_film(self) -> Option<FilmResult> {
        let film = self.about.into_film()?;
        let crew = self.credits.map(|credits| credits.crew).unwrap_or_default();
        Some(FilmResult {
            genres: self.genres.into_iter().map(|genre| genre.name).collect(),
            summary: film.summary.or_else(|| in_english(self.translations)),
            minutes: self.runtime.filter(|minutes| *minutes > 0),
            studio: first(self.production_companies),
            directors: line(
                (crew.into_iter())
                    .filter(|person| person.job == "Director")
                    .map(|person| person.name),
            ),
            ..film
        })
    }
}

impl WholeSeries {
    fn into_series(self) -> Option<SeriesResult> {
        let is_over = OVER.contains(&self.status.as_str());
        let mut seasons: Vec<&Season> = (self.seasons.iter())
            // The specials are the season 0.
            .filter(|season| season.season_number > 0)
            .collect();
        seasons.sort_by_key(|season| season.season_number);
        let last = self.last_episode_to_air;
        let episodes = match is_over {
            true => self.number_of_episodes,
            // The number of all counts those announced, which nobody could have watched.
            false => aired(&seasons, last.as_ref()).or(self.number_of_episodes),
        };
        let series = self.about.into_series()?;
        Some(SeriesResult {
            is_ongoing: !is_over,
            episodes: episodes.filter(|count| *count > 0),
            seasons: seasons.iter().map(|season| season.episode_count).collect(),
            genres: self.genres.into_iter().map(|genre| genre.name).collect(),
            summary: series.summary.or_else(|| in_english(self.translations)),
            minutes: (self.episode_run_time.first().copied())
                .or_else(|| last.and_then(|last| last.runtime))
                .filter(|minutes| *minutes > 0),
            network: first(self.networks),
            creators: line(self.created_by.into_iter().map(|person| person.name)),
            ..series
        })
    }
}

/// How many aired until the last one that did.
fn aired(seasons: &[&Season], last: Option<&Episode>) -> Option<u32> {
    let last = last.filter(|last| last.season_number > 0)?;
    let current = seasons
        .iter()
        .find(|season| season.season_number == last.season_number)?;
    let before: u32 = (seasons.iter())
        .filter(|season| season.season_number < last.season_number)
        .map(|season| season.episode_count)
        .sum();
    // Some are numbered from the first of all, not of their season.
    Some(before + last.episode_number.min(current.episode_count))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn season(season_number: u32, episode_count: u32) -> Season {
        Season {
            season_number,
            episode_count,
        }
    }

    #[test]
    fn what_aired_is_counted_up_to_the_last_episode() {
        let (one, two) = (season(1, 10), season(2, 8));
        let seasons = [&one, &two];
        let last = |season_number, episode_number| Episode {
            season_number,
            episode_number,
            runtime: None,
        };
        assert_eq!(aired(&seasons, Some(&last(2, 3))), Some(13));
        assert_eq!(aired(&seasons, Some(&last(1, 10))), Some(10));
        // Numbered from the first of all.
        assert_eq!(aired(&seasons, Some(&last(2, 18))), Some(18));
        // A special, a season it does not list, and none.
        assert_eq!(aired(&seasons, Some(&last(0, 1))), None);
        assert_eq!(aired(&seasons, Some(&last(3, 1))), None);
        assert_eq!(aired(&seasons, None), None);
    }
}
