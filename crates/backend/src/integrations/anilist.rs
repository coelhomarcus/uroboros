//! AniList: what describes an anime, by its GraphQL API. Reading it is public, so it needs no key and
//! no account is ever read: the catalogue of anime is filled by hand.

use chrono::{DateTime, NaiveDate};
use reqwest::Client;
use serde::Deserialize;
use serde_json::{Value, json};
use uroboros_shared::{AnimeFormat, AnimeResult, AnimeSeason, NextEpisode};

use super::{fetch_json, fetch_known};
use crate::error::{Error, Result};

const NAME: &str = "AniList";
/// One page of results is all a search shows.
const SEARCH_SIZE: u32 = 20;

/// The fields of an anime the catalogue keeps, in every query.
const MEDIA_FIELDS: &str = "
    id idMal format episodes season seasonYear genres isAdult bannerImage synonyms
    title { romaji english native }
    startDate { year month day }
    studios(isMain: true) { nodes { name } }
    description(asHtml: false)
    coverImage { extraLarge large }
    nextAiringEpisode { episode airingAt }
";

pub struct AniList {
    http: Client,
    api: String,
}

#[derive(Deserialize)]
struct Reply<T> {
    data: Option<T>,
    #[serde(default)]
    errors: Vec<GraphError>,
}

#[derive(Deserialize)]
struct GraphError {
    message: String,
}

#[derive(Deserialize)]
struct SearchData {
    #[serde(rename = "Page")]
    page: Page,
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    media: Vec<Media>,
}

#[derive(Deserialize)]
struct OneData {
    #[serde(rename = "Media")]
    media: Option<Media>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Media {
    id: i64,
    id_mal: Option<i64>,
    title: Titles,
    format: Option<String>,
    episodes: Option<u32>,
    season: Option<String>,
    season_year: Option<i32>,
    start_date: Option<FuzzyDate>,
    studios: Option<Studios>,
    #[serde(default)]
    genres: Vec<String>,
    #[serde(default)]
    synonyms: Vec<String>,
    description: Option<String>,
    cover_image: Option<Cover>,
    banner_image: Option<String>,
    #[serde(default)]
    is_adult: bool,
    next_airing_episode: Option<Airing>,
}

#[derive(Deserialize)]
struct Titles {
    romaji: Option<String>,
    english: Option<String>,
    native: Option<String>,
}

/// A date of which only the year, or the year and the month, may be known.
#[derive(Deserialize)]
struct FuzzyDate {
    year: Option<i32>,
    month: Option<u32>,
    day: Option<u32>,
}

#[derive(Deserialize)]
struct Studios {
    #[serde(default)]
    nodes: Vec<Studio>,
}

#[derive(Deserialize)]
struct Studio {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Cover {
    extra_large: Option<String>,
    large: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Airing {
    episode: u32,
    /// Seconds since the epoch.
    airing_at: i64,
}

impl AniList {
    pub fn new(http: Client, api: String) -> Self {
        Self { http, api }
    }

    /// The anime that may be the one searched for, the closest first.
    pub async fn search(&self, query: &str) -> Result<Vec<AnimeResult>> {
        let graph = format!(
            "query ($search: String, $size: Int) {{
                Page(perPage: $size) {{
                    media(search: $search, type: ANIME, sort: SEARCH_MATCH) {{ {MEDIA_FIELDS} }}
                }}
            }}"
        );
        let variables = json!({ "search": query, "size": SEARCH_SIZE });
        let reply: Reply<SearchData> = fetch_json(NAME, self.request(&graph, variables)).await?;
        let data = answer(reply)?;
        Ok(data
            .page
            .media
            .into_iter()
            .map(Media::into_result)
            .collect())
    }

    /// One anime by its id. `None` when AniList has none of that id.
    pub async fn anime(&self, id: i64) -> Result<Option<AnimeResult>> {
        let graph =
            format!("query ($id: Int) {{ Media(id: $id, type: ANIME) {{ {MEDIA_FIELDS} }} }}");
        let reply: Option<Reply<OneData>> =
            fetch_known(NAME, self.request(&graph, json!({ "id": id }))).await?;
        let Some(reply) = reply else {
            return Ok(None);
        };
        Ok(answer(reply)?.media.map(Media::into_result))
    }

    fn request(&self, query: &str, variables: Value) -> reqwest::RequestBuilder {
        self.http
            .post(&self.api)
            .header(reqwest::header::ACCEPT, "application/json")
            .json(&json!({ "query": query, "variables": variables }))
    }
}

/// The data of a reply, or what AniList said went wrong.
fn answer<T>(reply: Reply<T>) -> Result<T> {
    match (reply.data, reply.errors.into_iter().next()) {
        (Some(data), _) => Ok(data),
        (None, Some(error)) => Err(Error::upstream(NAME, error.message)),
        (None, None) => Err(Error::upstream(NAME, "the reply had no data")),
    }
}

impl Media {
    fn into_result(self) -> AnimeResult {
        let Titles {
            romaji,
            english,
            native,
        } = self.title;
        let title = (english.clone().or_else(|| romaji.clone()))
            .or_else(|| native.clone())
            .unwrap_or_else(|| format!("AniList {}", self.id));
        // The romaji is kept apart only when it is not the title already.
        let romaji = romaji.filter(|romaji| *romaji != title);
        let cover = self.cover_image.and_then(|c| c.extra_large.or(c.large));
        AnimeResult {
            anilist_id: self.id,
            mal_id: self.id_mal,
            title,
            title_romaji: romaji,
            title_native: native,
            synonyms: self.synonyms,
            format: self.format.as_deref().and_then(format),
            episodes: self.episodes.filter(|count| *count > 0),
            season: self.season.as_deref().and_then(season),
            season_year: self.season_year,
            aired_on: self.start_date.and_then(FuzzyDate::into_date),
            studio: self
                .studios
                .and_then(|studios| studios.nodes.into_iter().next())
                .map(|studio| studio.name),
            genres: self.genres,
            summary: self
                .description
                .as_deref()
                .map(plain)
                .filter(|text| !text.is_empty()),
            cover_url: cover,
            cover_explicit: self.is_adult,
            banner_url: self.banner_image,
            next_episode: self.next_airing_episode.and_then(|airing| {
                Some(NextEpisode {
                    episode: airing.episode,
                    airs_at: DateTime::from_timestamp(airing.airing_at, 0)?,
                })
            }),
        }
    }
}

impl FuzzyDate {
    /// As precise as AniList knows it: the first of the month, or of the year, when that is all.
    fn into_date(self) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(self.year?, self.month.unwrap_or(1), self.day.unwrap_or(1))
    }
}

fn format(value: &str) -> Option<AnimeFormat> {
    Some(match value {
        "TV" => AnimeFormat::Tv,
        "TV_SHORT" => AnimeFormat::TvShort,
        "MOVIE" => AnimeFormat::Movie,
        "SPECIAL" => AnimeFormat::Special,
        "OVA" => AnimeFormat::Ova,
        "ONA" => AnimeFormat::Ona,
        "MUSIC" => AnimeFormat::Music,
        _ => return None,
    })
}

fn season(value: &str) -> Option<AnimeSeason> {
    Some(match value {
        "WINTER" => AnimeSeason::Winter,
        "SPRING" => AnimeSeason::Spring,
        "SUMMER" => AnimeSeason::Summer,
        "FALL" => AnimeSeason::Fall,
        _ => return None,
    })
}

/// The description as text. Even without HTML, AniList leaves line breaks and emphasis as tags.
fn plain(description: &str) -> String {
    let with_breaks = description
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n");
    let mut text = String::with_capacity(with_breaks.len());
    let mut in_tag = false;
    let mut chars = with_breaks.chars().peekable();
    while let Some(c) = chars.next() {
        // A tag starts with a name or a slash; any other `<` is the text's own.
        let opens_tag = c == '<'
            && chars
                .peek()
                .is_some_and(|n| n.is_ascii_alphabetic() || *n == '/');
        match c {
            '<' if opens_tag => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    // A break and a newline of its own make two lines where one was meant.
    let mut lines: Vec<&str> = Vec::new();
    for line in text.lines().map(str::trim) {
        if !(line.is_empty() && lines.last().is_none_or(|last| last.is_empty())) {
            lines.push(line);
        }
    }
    lines.join("\n").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions_lose_their_tags_and_doubled_breaks() {
        assert_eq!(
            plain("A <i>quiet</i> town.<br>\n<br>\nThen 3 < 4.<br>(Source: Crunchyroll)"),
            "A quiet town.\n\nThen 3 < 4.\n(Source: Crunchyroll)"
        );
    }

    #[test]
    fn dates_are_as_precise_as_known() {
        let date = |year, month, day| FuzzyDate { year, month, day }.into_date();
        assert_eq!(
            date(Some(2023), Some(10), Some(6)),
            NaiveDate::from_ymd_opt(2023, 10, 6)
        );
        assert_eq!(
            date(Some(2027), Some(4), None),
            NaiveDate::from_ymd_opt(2027, 4, 1)
        );
        assert_eq!(date(None, Some(4), Some(1)), None);
    }
}
