//! The anime, of what the screens they share with the manga and the comics show ([`super::media`]). Each season and
//! each film is one of its own, as AniList counts them. Every one is added by hand; the sites only
//! describe them.

use chrono::{DateTime, NaiveDate, Utc};
use gpui_kit::assets::IconName;
use gpui_kit::{App, Window};
use uroboros_shared::{
    Anime, AnimeInput, AnimeResult, AnimeStatus, GalleryOwner, Library, MediaKind, MediaSource,
    WatchEntry, WatchInput,
};

use super::media::{self, Media, Record, Seen, Sorts, Text};
use crate::{
    api::{Api, ApiError, ApiResult},
    edit::Edit,
    format,
    nav::{Group, MediaShelf, Route},
    state::{AppState, remove_anime},
};

media::input!(AnimeInput, AnimeStatus, Watching, |data| {
    title_romaji: data.title_romaji.as_ref(),
    title_native: data.title_native.as_ref(),
    genres: &data.genres,
    anilist_id: data.anilist_id,
    mal_id: data.mal_id,
    comicvine_id: None,
});

static TEXT: Text = Text {
    name: "Anime",
    done: "Assistido",
    search: "Buscar nos animes",
    name_it: "Nome do anime",
    finds: "Cada temporada e cada filme é um anime à parte.",
    no_catalogue: "Procure um no AniList e diga onde ele está para você: assistindo, na fila ou já visto.",
    how_done: "Um anime entra aqui quando você registra que o assistiu até o fim, na página dele.",
    never_done: "Você ainda não registrou que assistiu a este anime.",
    done_again: "Assistiu de novo",
    begin_again: "Assistir novamente",
    records: ("registro de assistido", "registros de assistido"),
    thoughts: "O que achou? O final, os personagens, com quem assistiu...",
    current: IconName::Play,
    sorts: Sorts::new("Assistidos por último", "Estreia", IconName::Play),
    entry_key: "watch",
};

impl Media for Anime {
    type Input = AnimeInput;
    type Entry = WatchEntry;

    const KIND: MediaKind = MediaKind::Anime;
    const GROUP: Group = Group::Anime;
    const TEXT: &'static Text = &TEXT;
    const HOME: Route = Route::Anime;
    // The covers of MyAnimeList are as published.
    const SOURCES: &'static [MediaSource] = &[MediaSource::Mal, MediaSource::Anilist];

    fn id(&self) -> i64 {
        self.id
    }

    fn data(&self) -> &AnimeInput {
        &self.data
    }

    fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    fn all(library: &Library) -> &[Self] {
        &library.anime
    }

    fn entries(library: &Library) -> &[WatchEntry] {
        &library.watched
    }

    fn find(state: &AppState, id: i64) -> Option<&Self> {
        state.anime(id)
    }

    fn entries_of(state: &AppState, id: i64) -> Vec<WatchEntry> {
        state.watches_of(id).cloned().collect()
    }

    fn seen(entry: &WatchEntry) -> Seen<'_> {
        let data = &entry.data;
        Seen {
            id: entry.id,
            work: data.anime_id,
            started_on: data.started_on,
            finished_on: data.finished_on,
            notes: &data.notes,
            rating: data.rating,
        }
    }

    fn on_shelf(shelf: MediaShelf) -> Route {
        Route::AnimeShelf(shelf)
    }

    fn page(id: i64) -> Route {
        Route::AnimePage(id)
    }

    fn owner(id: i64) -> GalleryOwner {
        GalleryOwner::Anime(id)
    }

    fn by(data: &AnimeInput) -> Option<&String> {
        data.studio.as_ref()
    }

    fn format(data: &AnimeInput) -> Option<String> {
        (data.format).map(|format| format::anime_format(format).to_owned())
    }

    fn released_on(data: &AnimeInput) -> Option<NaiveDate> {
        data.aired_on
    }

    fn total(data: &AnimeInput) -> Option<u32> {
        data.episodes
    }

    fn counts(data: &AnimeInput) -> Vec<(&'static str, Option<u32>)> {
        vec![("Total de episódios", data.episodes)]
    }

    fn set_counts(data: &mut AnimeInput, counts: &[Option<u32>]) {
        if let [episodes] = *counts {
            data.episodes = episodes;
        }
    }

    fn details(data: &AnimeInput) -> Vec<String> {
        [
            Self::format(data),
            season(data),
            episodes(data),
            data.studio.clone(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn facts(data: &AnimeInput) -> Vec<(&'static str, String)> {
        [
            ("Formato", Self::format(data)),
            ("Episódios", episodes(data)),
            ("Temporada", season(data)),
            ("Estreia", data.aired_on.map(format::date)),
            ("Estúdio", data.studio.clone()),
            ("Em japonês", data.title_native.clone()),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect()
    }

    async fn create(api: Api, input: AnimeInput) -> ApiResult<Self> {
        api.create_anime(input).await
    }

    async fn update(api: Api, id: i64, input: AnimeInput) -> ApiResult<Self> {
        api.update_anime(id, input).await
    }

    async fn search(
        api: Api,
        source: MediaSource,
        query: String,
    ) -> ApiResult<Vec<(MediaSource, AnimeInput)>> {
        let found = api.search_anime(source, query).await?;
        Ok((found.iter().map(|one| (one.source, one.input()))).collect())
    }

    async fn look_up(api: Api, source: MediaSource, id: i64) -> ApiResult<AnimeInput> {
        let found = match source {
            MediaSource::Anilist => api.anilist_anime(id).await,
            MediaSource::Mal => api.mal_anime(id).await,
            MediaSource::ComicVine => Err(ApiError::NotFound),
        };
        found.as_ref().map(AnimeResult::input).map_err(Clone::clone)
    }

    async fn record(api: Api, entry: Option<i64>, work: i64, record: Record) -> ApiResult<Edit> {
        let input = WatchInput {
            anime_id: work,
            started_on: record.started_on,
            finished_on: record.finished_on,
            notes: record.notes,
            rating: record.rating,
        };
        match entry {
            Some(id) => api.update_watch(id, input).await.map(Edit::Watch),
            None => api.create_watch(input).await.map(Edit::WatchCreated),
        }
    }

    async fn forget(api: Api, entry: i64) -> ApiResult<Edit> {
        api.delete_watch(entry).await?;
        Ok(Edit::WatchRemoved(entry))
    }

    fn remove(id: i64, window: &mut Window, cx: &mut App) {
        remove_anime(id, window, cx);
    }
}

fn season(data: &AnimeInput) -> Option<String> {
    (data.season).map(|season| format::anime_season(season, data.season_year))
}

fn episodes(data: &AnimeInput) -> Option<String> {
    (data.episodes).map(|n| format::count(n as usize, "episódio", "episódios"))
}
