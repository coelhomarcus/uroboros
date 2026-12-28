//! The manga, of what the screens they share with the anime and the comics show ([`super::media`]): light novels,
//! one-shots, manhwas and manhuas with them. Every one is added by hand; the sites only describe
//! them.

use chrono::{DateTime, NaiveDate, Utc};
use gpui_kit::assets::IconName;
use gpui_kit::{App, Window};
use uroboros_shared::{
    GalleryOwner, Library, Manga, MangaInput, MangaResult, MangaStatus, MediaKind, MediaSource,
    ReadEntry, ReadInput,
};

use super::media::{self, Media, Record, Seen, Sorts, Text};
use crate::{
    api::{Api, ApiError, ApiResult, OnSites},
    edit::Edit,
    format,
    nav::{Group, MediaShelf, Route},
    state::{AppState, remove_manga},
};

media::input!(MangaInput, MangaStatus, Reading, progress, |data| {
    title_romaji: data.title_romaji.as_ref(),
    title_native: data.title_native.as_ref(),
    genres: &data.genres,
    anilist_id: data.anilist_id,
    mal_id: data.mal_id,
    comicvine_id: None,
    tmdb_id: None,
});

static TEXT: Text = Text {
    name: "Mangá",
    done: "Lido",
    search: "Buscar nos mangás",
    name_it: "Nome do mangá",
    finds: "Ela traz light novels, manhwas e manhuas também.",
    no_catalogue: "Procure um no AniList, light novels também, e diga onde ele está para você.",
    how_done: "Um mangá entra aqui quando você o marca como lido.",
    never_done: "Você ainda não marcou este mangá como lido.",
    done_again: "Leu de novo",
    begin_again: "Ler novamente",
    records: ("registro de leitura", "registros de leitura"),
    thoughts: "O que achou? O final, os personagens, a arte...",
    current: IconName::BookOpen,
    sorts: Sorts::new("Lidos por último", "Publicação", IconName::BookOpen),
    entry_key: "read",
};

impl Media for Manga {
    type Input = MangaInput;
    type Entry = ReadEntry;

    const KIND: MediaKind = MediaKind::Manga;
    const GROUP: Group = Group::Manga;
    const TEXT: &'static Text = &TEXT;
    const HOME: Route = Route::Manga;
    // The covers of MyAnimeList are as published.
    const SOURCES: &'static [MediaSource] = &[MediaSource::Mal, MediaSource::Anilist];

    fn id(&self) -> i64 {
        self.id
    }

    fn data(&self) -> &MangaInput {
        &self.data
    }

    fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    fn all(library: &Library) -> &[Self] {
        &library.manga
    }

    fn entries(library: &Library) -> &[ReadEntry] {
        &library.read
    }

    fn find(state: &AppState, id: i64) -> Option<&Self> {
        state.manga(id)
    }

    fn entries_of(state: &AppState, id: i64) -> Vec<ReadEntry> {
        state.reads_of(id).cloned().collect()
    }

    fn seen(entry: &ReadEntry) -> Seen<'_> {
        let data = &entry.data;
        Seen {
            id: entry.id,
            work: data.manga_id,
            started_on: data.started_on,
            finished_on: data.finished_on,
            notes: &data.notes,
            rating: data.rating,
        }
    }

    fn on_shelf(shelf: MediaShelf) -> Route {
        Route::MangaShelf(shelf)
    }

    fn page(id: i64) -> Route {
        Route::MangaPage(id)
    }

    fn owner(id: i64) -> GalleryOwner {
        GalleryOwner::Manga(id)
    }

    fn by(data: &MangaInput) -> Option<&String> {
        data.authors.as_ref()
    }

    fn format(data: &MangaInput) -> Option<String> {
        (data.format).map(|format| format::manga_format(format, data.country.as_deref()).to_owned())
    }

    fn released_on(data: &MangaInput) -> Option<NaiveDate> {
        data.published_on
    }

    fn total(data: &MangaInput) -> Option<u32> {
        data.total()
    }

    fn counts(data: &MangaInput) -> Vec<(&'static str, Option<u32>)> {
        vec![
            ("Total de capítulos", data.chapters),
            ("Total de volumes", data.volumes),
        ]
    }

    fn set_counts(data: &mut MangaInput, counts: &[Option<u32>]) {
        if let [chapters, volumes] = *counts {
            (data.chapters, data.volumes) = (chapters, volumes);
        }
    }

    fn counts_volumes(data: &MangaInput) -> bool {
        data.counts_volumes()
    }

    fn details(data: &MangaInput) -> Vec<String> {
        [
            Self::format(data),
            data.published_on.map(|on| on.format("%Y").to_string()),
            chapters(data).or(volumes(data)),
            data.authors.clone(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn facts(data: &MangaInput) -> Vec<(&'static str, String)> {
        [
            ("Formato", Self::format(data)),
            ("Capítulos", chapters(data)),
            ("Volumes", volumes(data)),
            ("Publicação", data.published_on.map(format::date)),
            ("Autores", data.authors.clone()),
            ("Título original", data.title_native.clone()),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect()
    }

    async fn create(api: Api, input: MangaInput) -> ApiResult<Self> {
        api.create_manga(input).await
    }

    async fn update(api: Api, id: i64, input: MangaInput) -> ApiResult<Self> {
        api.update_manga(id, input).await
    }

    async fn search(
        api: Api,
        source: MediaSource,
        query: String,
    ) -> ApiResult<Vec<(MediaSource, MangaInput)>> {
        let found = api.search_manga(source, query).await?;
        Ok((found.iter().map(|one| (one.source, one.input()))).collect())
    }

    async fn look_up(api: Api, on: OnSites) -> ApiResult<MangaInput> {
        let found = match on.source() {
            Some((MediaSource::Anilist, id)) => api.anilist_manga(id).await,
            Some((MediaSource::Mal, id)) => api.mal_manga(id).await,
            _ => Err(ApiError::NotFound),
        };
        found.as_ref().map(MangaResult::input).map_err(Clone::clone)
    }

    async fn record(api: Api, entry: Option<i64>, work: i64, record: Record) -> ApiResult<Edit> {
        let input = ReadInput {
            manga_id: work,
            started_on: record.started_on,
            finished_on: record.finished_on,
            notes: record.notes,
            rating: record.rating,
        };
        match entry {
            Some(id) => api.update_read(id, input).await.map(Edit::Read),
            None => api.create_read(input).await.map(Edit::ReadCreated),
        }
    }

    async fn forget(api: Api, entry: i64) -> ApiResult<Edit> {
        api.delete_read(entry).await?;
        Ok(Edit::ReadRemoved(entry))
    }

    fn remove(id: i64, window: &mut Window, cx: &mut App) {
        remove_manga(id, window, cx);
    }
}

fn chapters(data: &MangaInput) -> Option<String> {
    (data.chapters).map(|n| format::count(n as usize, "capítulo", "capítulos"))
}

fn volumes(data: &MangaInput) -> Option<String> {
    (data.volumes).map(|n| format::count(n as usize, "volume", "volumes"))
}
