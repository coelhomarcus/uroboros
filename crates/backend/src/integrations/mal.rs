//! MyAnimeList, by its official API: a second source of anime and manga beside AniList, and how its
//! users rate them. It takes the Client ID of an app the user registers; no account is ever read.

use chrono::NaiveDate;
use reqwest::Client;
use serde::Deserialize;
use uroboros_shared::{
    AnimeFormat, AnimeResult, AnimeSeason, MalStats, MangaFormat, MangaResult, MediaKind,
    MediaSource,
};

use super::{fetch_json, fetch_known};
use crate::error::{Error, Result};

const NAME: &str = "MyAnimeList";
/// One page of results is all a search shows.
const SEARCH_SIZE: &str = "20";
/// MyAnimeList refuses a search shorter than this.
const SHORTEST_QUERY: usize = 3;
const ANIME_FIELDS: &str = "id,title,main_picture,alternative_titles,start_date,synopsis,genres,\
                            media_type,num_episodes,start_season,studios,nsfw";
const MANGA_FIELDS: &str = "id,title,main_picture,alternative_titles,start_date,synopsis,genres,\
                            media_type,num_chapters,num_volumes,authors{first_name,last_name},nsfw";
const STATS_FIELDS: &str = "mean,rank,popularity,num_list_users";

pub struct Mal {
    http: Client,
    api: String,
    client_id: Option<String>,
}

#[derive(Deserialize)]
struct Found {
    #[serde(default)]
    data: Vec<Listed>,
}

#[derive(Deserialize)]
struct Listed {
    node: Node,
}

#[derive(Deserialize)]
struct Node {
    id: i64,
    title: String,
    main_picture: Option<Picture>,
    alternative_titles: Option<Alternatives>,
    /// `2023-09-29`, `2023-09` or `2023`.
    start_date: Option<String>,
    synopsis: Option<String>,
    #[serde(default)]
    genres: Vec<Named>,
    media_type: Option<String>,
    /// 0 while nobody knows.
    num_episodes: Option<u32>,
    num_chapters: Option<u32>,
    num_volumes: Option<u32>,
    start_season: Option<Season>,
    #[serde(default)]
    studios: Vec<Named>,
    #[serde(default)]
    authors: Vec<Author>,
    /// `white`, `gray` or `black`, the last for adults.
    nsfw: Option<String>,
}

/// What is asked of one whose pictures alone are wanted.
#[derive(Deserialize)]
struct Pictured {
    main_picture: Option<Picture>,
    #[serde(default)]
    pictures: Vec<Picture>,
}

#[derive(Deserialize)]
struct Picture {
    large: Option<String>,
    medium: Option<String>,
}

#[derive(Deserialize)]
struct Alternatives {
    en: Option<String>,
    ja: Option<String>,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct Season {
    year: Option<i32>,
    season: Option<String>,
}

#[derive(Deserialize)]
struct Author {
    node: AuthorName,
    role: Option<String>,
}

#[derive(Deserialize)]
struct AuthorName {
    first_name: Option<String>,
    last_name: Option<String>,
}

#[derive(Deserialize)]
struct Rated {
    mean: Option<f32>,
    rank: Option<u32>,
    popularity: Option<u32>,
    num_list_users: Option<u32>,
}

impl Mal {
    pub fn new(http: Client, api: String, client_id: Option<String>) -> Self {
        Self {
            http,
            api,
            client_id,
        }
    }

    /// Whether it would search for `query`: it refuses one shorter than three letters.
    pub fn takes(query: &str) -> bool {
        query.chars().count() >= SHORTEST_QUERY
    }

    pub fn is_configured(&self) -> bool {
        self.client_id.is_some()
    }

    pub async fn search_anime(&self, query: &str) -> Result<Vec<AnimeResult>> {
        let found = self.search("anime", ANIME_FIELDS, query).await?;
        Ok(found.into_iter().map(Node::into_anime).collect())
    }

    pub async fn search_manga(&self, query: &str) -> Result<Vec<MangaResult>> {
        let found = self.search("manga", MANGA_FIELDS, query).await?;
        Ok(found.into_iter().map(Node::into_manga).collect())
    }

    /// One anime by its id. `None` when MyAnimeList has none of that id.
    pub async fn anime(&self, id: i64) -> Result<Option<AnimeResult>> {
        let node: Option<Node> = self.one("anime", id, ANIME_FIELDS).await?;
        Ok(node.map(Node::into_anime))
    }

    pub async fn manga(&self, id: i64) -> Result<Option<MangaResult>> {
        let node: Option<Node> = self.one("manga", id, MANGA_FIELDS).await?;
        Ok(node.map(Node::into_manga))
    }

    /// The cover of an anime or a manga, as it was published, and nothing else of it.
    pub async fn cover(&self, kind: MediaKind, id: i64) -> Result<Option<String>> {
        let pictured: Option<Pictured> = self.one(kind.as_str(), id, "main_picture").await?;
        Ok((pictured.and_then(|pictured| pictured.main_picture))
            .and_then(|picture| picture.large.or(picture.medium)))
    }

    /// Every picture MyAnimeList has of an anime or a manga, its cover first: other posters, and
    /// for a manga the covers of its volumes.
    pub async fn pictures(&self, kind: MediaKind, id: i64) -> Result<Vec<String>> {
        let pictured: Option<Pictured> =
            self.one(kind.as_str(), id, "main_picture,pictures").await?;
        let Some(pictured) = pictured else {
            return Ok(vec![]);
        };
        let mut urls: Vec<String> = Vec::new();
        for picture in pictured.main_picture.into_iter().chain(pictured.pictures) {
            if let Some(url) = picture.large.or(picture.medium)
                && !urls.contains(&url)
            {
                urls.push(url);
            }
        }
        Ok(urls)
    }

    /// How the users of MyAnimeList rate an anime or a manga now.
    pub async fn stats(&self, kind: MediaKind, id: i64) -> Result<Option<MalStats>> {
        let rated: Option<Rated> = self.one(kind.as_str(), id, STATS_FIELDS).await?;
        Ok(rated.map(|rated| MalStats {
            mean: rated.mean.filter(|mean| *mean > 0.),
            rank: rated.rank,
            popularity: rated.popularity,
            members: rated.num_list_users,
        }))
    }

    async fn search(&self, kind: &str, fields: &str, query: &str) -> Result<Vec<Node>> {
        let client_id = self.client_id()?;
        if !Self::takes(query) {
            return Ok(vec![]);
        }
        let request = (self.http.get(format!("{}/{kind}", self.api)))
            .header("X-MAL-Client-ID", client_id)
            .query(&[
                ("q", query),
                ("limit", SEARCH_SIZE),
                ("fields", fields),
                ("nsfw", "true"),
            ]);
        let found: Found = fetch_json(NAME, request).await?;
        Ok(found.data.into_iter().map(|listed| listed.node).collect())
    }

    async fn one<T: serde::de::DeserializeOwned>(
        &self,
        kind: &str,
        id: i64,
        fields: &str,
    ) -> Result<Option<T>> {
        let client_id = self.client_id()?;
        let request = (self.http.get(format!("{}/{kind}/{id}", self.api)))
            .header("X-MAL-Client-ID", client_id)
            .query(&[("fields", fields)]);
        fetch_known(NAME, request).await
    }

    fn client_id(&self) -> Result<&str> {
        self.client_id
            .as_deref()
            .ok_or(Error::NotConfigured("MyAnimeList"))
    }
}

impl Node {
    /// The English title when there is one, else the one MyAnimeList gives, which is the romaji;
    /// that one, when it is not the title already; and the Japanese one.
    fn titles(&mut self) -> (String, Option<String>, Option<String>) {
        let alternatives = self.alternative_titles.take();
        let (english, native) = match alternatives {
            Some(alternatives) => (alternatives.en, alternatives.ja),
            None => (None, None),
        };
        let english = english.filter(|title| !title.trim().is_empty());
        let romaji = std::mem::take(&mut self.title);
        let title = english.unwrap_or_else(|| romaji.clone());
        let romaji = Some(romaji).filter(|romaji| *romaji != title && !romaji.is_empty());
        let native = native.filter(|title| !title.trim().is_empty());
        (title, romaji, native)
    }

    fn cover(&mut self) -> Option<String> {
        self.main_picture.take().and_then(|p| p.large.or(p.medium))
    }

    fn is_explicit(&self) -> bool {
        self.nsfw.as_deref() == Some("black")
    }

    fn genres(&mut self) -> Vec<String> {
        std::mem::take(&mut self.genres)
            .into_iter()
            .map(|genre| genre.name)
            .collect()
    }

    fn into_anime(mut self) -> AnimeResult {
        let (title, title_romaji, title_native) = self.titles();
        let season = self.start_season.take();
        AnimeResult {
            source: MediaSource::Mal,
            anilist_id: None,
            mal_id: Some(self.id),
            title,
            title_romaji,
            title_native,
            format: self.media_type.as_deref().and_then(anime_format),
            episodes: self.num_episodes.filter(|count| *count > 0),
            season: (season.as_ref())
                .and_then(|season| season.season.as_deref())
                .and_then(anime_season),
            season_year: season.and_then(|season| season.year),
            aired_on: self.start_date.as_deref().and_then(date),
            studio: std::mem::take(&mut self.studios)
                .into_iter()
                .next()
                .map(|studio| studio.name),
            genres: self.genres(),
            summary: self
                .synopsis
                .as_deref()
                .map(synopsis)
                .filter(|s| !s.is_empty()),
            cover_url: self.cover(),
            cover_explicit: self.is_explicit(),
            banner_url: None,
        }
    }

    fn into_manga(mut self) -> MangaResult {
        let (title, title_romaji, title_native) = self.titles();
        let (format, country) = match self.media_type.as_deref().and_then(manga_format) {
            Some((format, country)) => (Some(format), country.map(str::to_owned)),
            None => (None, None),
        };
        MangaResult {
            source: MediaSource::Mal,
            anilist_id: None,
            mal_id: Some(self.id),
            title,
            title_romaji,
            title_native,
            format,
            country,
            chapters: self.num_chapters.filter(|count| *count > 0),
            volumes: self.num_volumes.filter(|count| *count > 0),
            published_on: self.start_date.as_deref().and_then(date),
            authors: authors(std::mem::take(&mut self.authors)),
            genres: self.genres(),
            summary: self
                .synopsis
                .as_deref()
                .map(synopsis)
                .filter(|s| !s.is_empty()),
            cover_url: self.cover(),
            cover_explicit: self.is_explicit(),
            banner_url: None,
        }
    }
}

/// Those who wrote and drew it, as one line, the name before the family name as it is said here.
fn authors(authors: Vec<Author>) -> Option<String> {
    let mut names: Vec<String> = Vec::new();
    for author in authors {
        let is_author = (author.role.as_deref())
            .is_none_or(|role| role.contains("Story") || role.contains("Art"));
        let name = [author.node.first_name, author.node.last_name]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if is_author && !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    (!names.is_empty()).then(|| names.join(", "))
}

/// As precise as MyAnimeList knows it: the first of the month, or of the year, when that is all.
fn date(value: &str) -> Option<NaiveDate> {
    let mut parts = value.split('-').map(str::parse::<u32>);
    let year = parts.next()?.ok()?;
    let month = parts.next().and_then(Result::ok).unwrap_or(1);
    let day = parts.next().and_then(Result::ok).unwrap_or(1);
    NaiveDate::from_ymd_opt(year.try_into().ok()?, month, day)
}

/// The synopsis without the credit MyAnimeList puts at its end.
fn synopsis(text: &str) -> String {
    let lines: Vec<&str> = (text.lines())
        .filter(|line| !line.trim_start().starts_with("[Written by MAL Rewrite]"))
        .collect();
    lines.join("\n").trim().to_owned()
}

fn anime_format(value: &str) -> Option<AnimeFormat> {
    Some(match value {
        "tv" => AnimeFormat::Tv,
        "movie" => AnimeFormat::Movie,
        "special" | "tv_special" => AnimeFormat::Special,
        "ova" => AnimeFormat::Ova,
        "ona" => AnimeFormat::Ona,
        "music" => AnimeFormat::Music,
        _ => return None,
    })
}

fn anime_season(value: &str) -> Option<AnimeSeason> {
    Some(match value {
        "winter" => AnimeSeason::Winter,
        "spring" => AnimeSeason::Spring,
        "summer" => AnimeSeason::Summer,
        "fall" => AnimeSeason::Fall,
        _ => return None,
    })
}

/// MyAnimeList calls a Korean manga a manhwa where AniList says where it comes from.
fn manga_format(value: &str) -> Option<(MangaFormat, Option<&'static str>)> {
    Some(match value {
        "manga" | "doujinshi" | "oel" => (MangaFormat::Manga, None),
        "manhwa" => (MangaFormat::Manga, Some("KR")),
        "manhua" => (MangaFormat::Manga, Some("CN")),
        "novel" | "light_novel" => (MangaFormat::Novel, None),
        "one_shot" => (MangaFormat::OneShot, None),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_as_precise_as_known() {
        assert_eq!(date("2023-09-29"), NaiveDate::from_ymd_opt(2023, 9, 29));
        assert_eq!(date("1989-08"), NaiveDate::from_ymd_opt(1989, 8, 1));
        assert_eq!(date("2027"), NaiveDate::from_ymd_opt(2027, 1, 1));
        assert_eq!(date(""), None);
    }

    #[test]
    fn the_synopsis_loses_its_credit() {
        assert_eq!(
            synopsis("Guts, a mercenary.\n\n[Written by MAL Rewrite]"),
            "Guts, a mercenary."
        );
    }
}
