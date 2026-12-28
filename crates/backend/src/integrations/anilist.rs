//! AniList: what describes an anime or a manga, by its GraphQL API. Reading it is public, so it needs
//! no key and no account is ever read: the catalogue of both is filled by hand.

use std::{collections::HashMap, time::Duration};

use chrono::{DateTime, NaiveDate, Utc};
use reqwest::Client;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use uroboros_shared::{
    AnimeFormat, AnimeOutlook, AnimeResult, AnimeSeason, DatePrecision, MangaFormat, MangaResult,
    MediaKind, MediaSource, MediaStage, NextEpisode, RelatedWork, Relation, Release, Sequel,
    WorkFormat,
};

use super::{fetch_known, fetch_within, patience};
use crate::error::{Error, Result};

const NAME: &str = "AniList";
/// One page of results is all a search shows.
const SEARCH_SIZE: u32 = 20;

/// The fields of a manga the catalogue keeps, in every query. Of the people who made it, those who
/// matter most come first: the authors are among them.
const MANGA_FIELDS: &str = "
    id idMal format chapters volumes countryOfOrigin genres isAdult bannerImage
    title { romaji english native }
    startDate { year month day }
    staff(perPage: 6, sort: RELEVANCE) { edges { role node { name { full } } } }
    description(asHtml: false)
    coverImage { extraLarge large }
";

/// The fields of an anime the catalogue keeps, in every query.
const MEDIA_FIELDS: &str = "
    id idMal format episodes season seasonYear genres isAdult bannerImage
    title { romaji english native }
    startDate { year month day }
    studios(isMain: true) { nodes { name } }
    description(asHtml: false)
    coverImage { extraLarge large }
";

/// What is tied to an anime or a manga. The second version of the types is the one that tells what it
/// was made from (`SOURCE`) from what was made from it.
const RELATION_FIELDS: &str = "
    relations { edges {
        relationType(version: 2)
        node {
            id idMal type status format countryOfOrigin isAdult
            title { romaji english native }
            startDate { year month day }
            coverImage { extraLarge large }
        }
    } }
";

/// What is coming of an anime, with its relations. A page has at most [`PAGE_SIZE`] of them.
const OUTLOOK_FIELDS: &str = "
    id idMal status episodes
    nextAiringEpisode { episode airingAt }
";
const PAGE_SIZE: usize = 50;

/// An anime of the catalogue, by what it is called on the sites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimeIds {
    /// In the catalogue.
    pub id: i64,
    pub anilist_id: Option<i64>,
    pub mal_id: Option<i64>,
}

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
struct PageData<T> {
    #[serde(rename = "Page")]
    page: Page<T>,
}

#[derive(Deserialize)]
struct Page<T> {
    media: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Coming {
    id: i64,
    id_mal: Option<i64>,
    status: Option<String>,
    episodes: Option<u32>,
    next_airing_episode: Option<Airing>,
    relations: Option<Relations>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Airing {
    episode: u32,
    /// In seconds.
    airing_at: i64,
}

#[derive(Deserialize)]
struct Relations {
    #[serde(default)]
    edges: Vec<RelationEdge>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RelationEdge {
    relation_type: Option<String>,
    node: Option<Related>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Related {
    id: i64,
    id_mal: Option<i64>,
    #[serde(rename = "type")]
    kind: Option<String>,
    status: Option<String>,
    format: Option<String>,
    country_of_origin: Option<String>,
    #[serde(default)]
    is_adult: bool,
    title: Titles,
    start_date: Option<FuzzyDate>,
    cover_image: Option<Cover>,
}

#[derive(Deserialize)]
struct OneData<T> {
    #[serde(rename = "Media")]
    media: Option<T>,
}

#[derive(Deserialize)]
struct Tied {
    relations: Option<Relations>,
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
    description: Option<String>,
    cover_image: Option<Cover>,
    banner_image: Option<String>,
    #[serde(default)]
    is_adult: bool,
    chapters: Option<u32>,
    volumes: Option<u32>,
    country_of_origin: Option<String>,
    staff: Option<Staff>,
}

#[derive(Deserialize)]
struct Staff {
    #[serde(default)]
    edges: Vec<Credit>,
}

#[derive(Deserialize)]
struct Credit {
    role: Option<String>,
    node: Person,
}

#[derive(Deserialize)]
struct Person {
    name: PersonName,
}

#[derive(Deserialize)]
struct PersonName {
    full: Option<String>,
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

impl AniList {
    pub fn new(http: Client, api: String) -> Self {
        Self { http, api }
    }

    /// The anime that may be the one searched for, the closest first.
    pub async fn search(&self, query: &str, patience: Duration) -> Result<Vec<AnimeResult>> {
        let found = (self.search_media("ANIME", MEDIA_FIELDS, query, patience)).await?;
        Ok(found.into_iter().map(Media::into_result).collect())
    }

    /// One anime by its id. `None` when AniList has none of that id.
    pub async fn anime(&self, id: i64) -> Result<Option<AnimeResult>> {
        let found = self.one_media("ANIME", MEDIA_FIELDS, id).await?;
        Ok(found.map(Media::into_result))
    }

    /// The manga, light novels included, that may be the one searched for, the closest first.
    pub async fn search_manga(&self, query: &str, patience: Duration) -> Result<Vec<MangaResult>> {
        let found = (self.search_media("MANGA", MANGA_FIELDS, query, patience)).await?;
        Ok(found.into_iter().map(Media::into_manga).collect())
    }

    /// One manga by its id. `None` when AniList has none of that id.
    pub async fn manga(&self, id: i64) -> Result<Option<MangaResult>> {
        let found = self.one_media("MANGA", MANGA_FIELDS, id).await?;
        Ok(found.map(Media::into_manga))
    }

    /// What is coming of each of `anime`, in the order AniList answers. Nobody waits for it, so it
    /// has the patience for a whole minute of its limit.
    pub async fn outlooks(&self, anime: &[AnimeIds]) -> Result<Vec<AnimeOutlook>> {
        let by_anilist: HashMap<i64, i64> = (anime.iter())
            .filter_map(|anime| Some((anime.anilist_id?, anime.id)))
            .collect();
        // Only those AniList is not known to have.
        let by_mal: HashMap<i64, i64> = (anime.iter())
            .filter(|anime| anime.anilist_id.is_none())
            .filter_map(|anime| Some((anime.mal_id?, anime.id)))
            .collect();
        let mut outlooks = Vec::new();
        for (argument, ours) in [("id_in", &by_anilist), ("idMal_in", &by_mal)] {
            let mut ids: Vec<i64> = ours.keys().copied().collect();
            ids.sort_unstable();
            for ids in ids.chunks(PAGE_SIZE) {
                let graph = format!(
                    "query ($ids: [Int]) {{
                        Page(perPage: {PAGE_SIZE}) {{
                            media({argument}: $ids, type: ANIME) {{ {OUTLOOK_FIELDS} {RELATION_FIELDS} }}
                        }}
                    }}"
                );
                let page: PageData<Coming> =
                    (self.ask(&graph, json!({ "ids": ids }), patience::BACKGROUND)).await?;
                outlooks.extend(page.page.media.into_iter().filter_map(|coming| {
                    let id = match argument {
                        "id_in" => ours.get(&coming.id),
                        _ => ours.get(&coming.id_mal?),
                    }?;
                    Some(coming.into_outlook(*id))
                }));
            }
        }
        Ok(outlooks)
    }

    /// What is tied to an anime or a manga: what it was made from, what comes before and after it.
    /// Empty when AniList does not have it. Without its id there, it is found by that of MyAnimeList.
    pub async fn relations(
        &self,
        kind: MediaKind,
        anilist_id: Option<i64>,
        mal_id: Option<i64>,
    ) -> Result<Vec<RelatedWork>> {
        let (argument, id) = match (anilist_id, mal_id) {
            (Some(id), _) => ("id", id),
            (None, Some(id)) => ("idMal", id),
            (None, None) => return Ok(Vec::new()),
        };
        let kind = kind.as_str().to_uppercase();
        let graph = format!(
            "query ($id: Int) {{ Media({argument}: $id, type: {kind}) {{ {RELATION_FIELDS} }} }}"
        );
        let tied: Option<Tied> = self.one(&graph, id).await?;
        let mut related: Vec<RelatedWork> = (tied.and_then(|tied| tied.relations).into_iter())
            .flat_map(|relations| relations.edges)
            .filter_map(|edge| {
                edge.node?
                    .into_work(relation(edge.relation_type.as_deref()))
            })
            .collect();
        related.sort_by_key(|work| {
            let starts = work.starts.and_then(|starts| starts.date);
            (work.relation, starts.is_none(), starts, work.anilist_id)
        });
        Ok(related)
    }

    async fn search_media(
        &self,
        kind: &str,
        fields: &str,
        query: &str,
        patience: Duration,
    ) -> Result<Vec<Media>> {
        let graph = format!(
            "query ($search: String, $size: Int) {{
                Page(perPage: $size) {{
                    media(search: $search, type: {kind}, sort: SEARCH_MATCH) {{ {fields} }}
                }}
            }}"
        );
        let variables = json!({ "search": query, "size": SEARCH_SIZE });
        let found: PageData<Media> = self.ask(&graph, variables, patience).await?;
        Ok(found.page.media)
    }

    async fn one_media(&self, kind: &str, fields: &str, id: i64) -> Result<Option<Media>> {
        let graph = format!("query ($id: Int) {{ Media(id: $id, type: {kind}) {{ {fields} }} }}");
        self.one(&graph, id).await
    }

    /// What `graph` asks of the one of `id`.
    async fn one<T: DeserializeOwned>(&self, graph: &str, id: i64) -> Result<Option<T>> {
        let reply: Option<Reply<OneData<T>>> =
            fetch_known(NAME, self.request(graph, json!({ "id": id }))).await?;
        let Some(reply) = reply else {
            return Ok(None);
        };
        Ok(answer(reply)?.media)
    }

    async fn ask<T: DeserializeOwned>(
        &self,
        query: &str,
        variables: Value,
        patience: Duration,
    ) -> Result<T> {
        let reply: Option<Reply<T>> =
            fetch_within(NAME, self.request(query, variables), patience).await?;
        answer(reply.ok_or_else(|| Error::upstream(NAME, "HTTP 404 Not Found"))?)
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

/// The title to show, the romaji when it is not that one already, and the native one.
fn titles(titles: Titles, id: i64) -> (String, Option<String>, Option<String>) {
    let Titles {
        romaji,
        english,
        native,
    } = titles;
    let title = (english.or_else(|| romaji.clone()))
        .or_else(|| native.clone())
        .unwrap_or_else(|| format!("AniList {id}"));
    let romaji = romaji.filter(|romaji| *romaji != title);
    (title, romaji, native)
}

/// Those who wrote and drew it, as one line. Translators, editors and the rest are left out.
fn authors(staff: Option<Staff>) -> Option<String> {
    let mut names: Vec<String> = Vec::new();
    for credit in staff.map(|staff| staff.edges).unwrap_or_default() {
        let role = credit.role.unwrap_or_default();
        let is_author = ["Story", "Art", "Original"]
            .iter()
            .any(|kind| role.starts_with(kind));
        if let Some(name) = credit.node.name.full.filter(|_| is_author)
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    (!names.is_empty()).then(|| names.join(", "))
}

impl Media {
    fn into_manga(self) -> MangaResult {
        let (title, romaji, native) = titles(self.title, self.id);
        MangaResult {
            source: MediaSource::Anilist,
            anilist_id: Some(self.id),
            mal_id: self.id_mal,
            title,
            title_romaji: romaji,
            title_native: native,
            format: self.format.as_deref().and_then(manga_format),
            country: self.country_of_origin,
            chapters: self.chapters.filter(|count| *count > 0),
            volumes: self.volumes.filter(|count| *count > 0),
            published_on: self.start_date.and_then(FuzzyDate::into_date),
            authors: authors(self.staff),
            genres: self.genres,
            summary: (self.description.as_deref())
                .map(plain)
                .filter(|text| !text.is_empty()),
            cover_url: self.cover_image.and_then(|c| c.extra_large.or(c.large)),
            cover_explicit: self.is_adult,
            banner_url: self.banner_image,
        }
    }

    fn into_result(self) -> AnimeResult {
        let (title, romaji, native) = titles(self.title, self.id);
        let cover = self.cover_image.and_then(|c| c.extra_large.or(c.large));
        AnimeResult {
            source: MediaSource::Anilist,
            anilist_id: Some(self.id),
            mal_id: self.id_mal,
            title,
            title_romaji: romaji,
            title_native: native,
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
        }
    }
}

impl Coming {
    fn into_outlook(self, anime_id: i64) -> AnimeOutlook {
        let stage = self.status.as_deref().and_then(stage);
        let next_episode = self.next_airing_episode.and_then(|next| {
            Some(NextEpisode {
                number: next.episode,
                airs_at: DateTime::<Utc>::from_timestamp(next.airing_at, 0)?,
            })
        });
        let aired = match (stage, &next_episode) {
            (_, Some(next)) => Some(next.number.saturating_sub(1)),
            (Some(MediaStage::Finished), None) => self.episodes.filter(|count| *count > 0),
            (Some(MediaStage::Announced), None) => Some(0),
            _ => None,
        };
        let mut sequels: Vec<Sequel> = (self.relations.into_iter())
            .flat_map(|relations| relations.edges)
            .filter(|relation| relation.relation_type.as_deref() == Some("SEQUEL"))
            .filter_map(|relation| relation.node?.into_sequel())
            .collect();
        // What has no date yet comes after what has.
        sequels.sort_by_key(|sequel| {
            let starts = sequel.starts.and_then(|starts| starts.date);
            (starts.is_none(), starts, sequel.anilist_id)
        });
        AnimeOutlook {
            anime_id,
            aired,
            next_episode,
            sequels,
        }
    }
}

impl Related {
    /// `None` for what is neither an anime nor a manga.
    fn into_work(self, relation: Relation) -> Option<RelatedWork> {
        let work = match self.kind.as_deref()? {
            "ANIME" => WorkFormat::Anime(self.format.as_deref().and_then(format)),
            "MANGA" => WorkFormat::Manga(self.format.as_deref().and_then(manga_format)),
            _ => return None,
        };
        let (title, ..) = titles(self.title, self.id);
        Some(RelatedWork {
            relation,
            anilist_id: self.id,
            mal_id: self.id_mal,
            title,
            work,
            country: self.country_of_origin,
            stage: self.status.as_deref().and_then(stage),
            starts: self.start_date.and_then(FuzzyDate::into_release),
            cover_url: self.cover_image.and_then(|c| c.extra_large.or(c.large)),
            cover_explicit: self.is_adult,
        })
    }

    /// `None` for what is no anime, such as the manga that goes on from it, and for one cancelled.
    fn into_sequel(self) -> Option<Sequel> {
        if self.kind.as_deref() != Some("ANIME") {
            return None;
        }
        let stage = stage(self.status.as_deref()?)?;
        let (title, ..) = titles(self.title, self.id);
        Some(Sequel {
            anilist_id: self.id,
            mal_id: self.id_mal,
            title,
            format: self.format.as_deref().and_then(format),
            stage,
            starts: self.start_date.and_then(FuzzyDate::into_release),
            cover_url: self.cover_image.and_then(|c| c.extra_large.or(c.large)),
            cover_explicit: self.is_adult,
        })
    }
}

/// A type AniList adds later is still a relation.
fn relation(value: Option<&str>) -> Relation {
    match value {
        Some("SOURCE") => Relation::Source,
        Some("ADAPTATION") => Relation::Adaptation,
        Some("PREQUEL") => Relation::Prequel,
        Some("SEQUEL") => Relation::Sequel,
        Some("PARENT") => Relation::Parent,
        Some("SIDE_STORY") => Relation::SideStory,
        Some("SPIN_OFF") => Relation::SpinOff,
        Some("ALTERNATIVE") => Relation::Alternative,
        Some("SUMMARY") => Relation::Summary,
        Some("COMPILATION") => Relation::Compilation,
        Some("CONTAINS") => Relation::Contains,
        Some("CHARACTER") => Relation::Character,
        _ => Relation::Other,
    }
}

/// `None` for one cancelled, of which nothing comes.
fn stage(status: &str) -> Option<MediaStage> {
    Some(match status {
        "NOT_YET_RELEASED" => MediaStage::Announced,
        "RELEASING" | "HIATUS" => MediaStage::Airing,
        "FINISHED" => MediaStage::Finished,
        _ => return None,
    })
}

impl FuzzyDate {
    /// The same, saying how much of it is known.
    fn into_release(self) -> Option<Release> {
        let precision = match (self.month, self.day) {
            (Some(_), Some(_)) => DatePrecision::Day,
            (Some(_), None) => DatePrecision::Month,
            (None, _) => DatePrecision::Year,
        };
        Some(Release::within(self.into_date()?, precision))
    }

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

fn manga_format(value: &str) -> Option<MangaFormat> {
    Some(match value {
        "MANGA" => MangaFormat::Manga,
        "NOVEL" => MangaFormat::Novel,
        "ONE_SHOT" => MangaFormat::OneShot,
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
pub(super) fn plain(description: &str) -> String {
    let with_breaks = without_spoilers(description)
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
    decode_entities(lines.join("\n").trim())
}

/// Takes out what AniList marks as a spoiler, `~!` to `!~`: a synopsis is read before watching.
fn without_spoilers(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("~!") {
        kept.push_str(&rest[..start]);
        rest = match rest[start..].find("!~") {
            Some(end) => &rest[start + end + 2..],
            // Never closed: the rest is the spoiler.
            None => "",
        };
    }
    kept.push_str(rest);
    kept
}

/// The characters AniList leaves written as HTML entities.
fn decode_entities(text: &str) -> String {
    const ENTITIES: [(&str, &str); 7] = [
        ("&quot;", "\""),
        ("&#039;", "'"),
        ("&#39;", "'"),
        ("&apos;", "'"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&nbsp;", " "),
    ];
    let decoded = ENTITIES
        .iter()
        .fold(text.to_owned(), |text, (entity, character)| {
            text.replace(entity, character)
        });
    // Last, so that an ampersand it brings back is not read as the start of another.
    decoded.replace("&amp;", "&")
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
    fn spoilers_and_entities_do_not_reach_the_synopsis() {
        assert_eq!(
            plain("Tom &amp; Jerry&#039;s ~!he dies!~ story.<br>~!unclosed"),
            "Tom & Jerry's  story."
        );
        assert_eq!(decode_entities("&amp;lt;"), "&lt;");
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
