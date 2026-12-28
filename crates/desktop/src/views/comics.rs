//! The comics, of what the screens they share with the anime and the manga show ([`super::media`]):
//! each series, or book, is one of its own, as Comic Vine counts its volumes. Every one is added by
//! hand; the site only describes them.

use chrono::{DateTime, NaiveDate, Utc};
use gpui_kit::assets::IconName;
use gpui_kit::{App, Window};
use uroboros_shared::{
    Comic, ComicInput, ComicReadEntry, ComicReadInput, ComicResult, ComicStatus, GalleryOwner,
    Library, MediaKind, MediaSource,
};

use super::media::{self, Media, Record, Seen, Sorts, Text};
use crate::{
    api::{Api, ApiError, ApiResult},
    edit::Edit,
    format,
    nav::{Group, MediaShelf, Route},
    state::{AppState, remove_comic},
};

media::input!(ComicInput, ComicStatus, Reading, |data| {
    title_romaji: None,
    title_native: None,
    genres: &[],
    anilist_id: None,
    mal_id: None,
    comicvine_id: data.comicvine_id,
});

static TEXT: Text = Text {
    name: "Quadrinho",
    done: "Lido",
    search: "Buscar nos quadrinhos",
    name_it: "Nome do quadrinho, em inglês",
    finds: "Cada série é um quadrinho à parte: o ano diz qual é qual.",
    no_catalogue: "Procure uma série ou um livro, como Absolute Batman, e diga onde está para você.",
    how_done: "Um quadrinho entra aqui quando você registra que o leu até o fim, na página dele.",
    never_done: "Você ainda não registrou que leu este quadrinho.",
    done_again: "Leu de novo",
    begin_again: "Ler novamente",
    records: ("registro de leitura", "registros de leitura"),
    thoughts: "O que achou? O final, os personagens, a arte...",
    current: IconName::BookOpen,
    sorts: Sorts::new("Lidos por último", "Publicação", IconName::BookOpen),
    entry_key: "comic-read",
};

impl Media for Comic {
    type Input = ComicInput;
    type Entry = ComicReadEntry;

    const KIND: MediaKind = MediaKind::Comic;
    const GROUP: Group = Group::Comics;
    const TEXT: &'static Text = &TEXT;
    const HOME: Route = Route::Comics;
    const SOURCES: &'static [MediaSource] = &[MediaSource::ComicVine];

    fn id(&self) -> i64 {
        self.id
    }

    fn data(&self) -> &ComicInput {
        &self.data
    }

    fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    fn all(library: &Library) -> &[Self] {
        &library.comics
    }

    fn entries(library: &Library) -> &[ComicReadEntry] {
        &library.comic_reads
    }

    fn find(state: &AppState, id: i64) -> Option<&Self> {
        state.comic(id)
    }

    fn entries_of(state: &AppState, id: i64) -> Vec<ComicReadEntry> {
        state.comic_reads_of(id).cloned().collect()
    }

    fn seen(entry: &ComicReadEntry) -> Seen<'_> {
        let data = &entry.data;
        Seen {
            id: entry.id,
            work: data.comic_id,
            started_on: data.started_on,
            finished_on: data.finished_on,
            notes: &data.notes,
            rating: data.rating,
        }
    }

    fn on_shelf(shelf: MediaShelf) -> Route {
        Route::ComicShelf(shelf)
    }

    fn page(id: i64) -> Route {
        Route::ComicPage(id)
    }

    fn owner(id: i64) -> GalleryOwner {
        GalleryOwner::Comic(id)
    }

    fn by(data: &ComicInput) -> Option<&String> {
        data.authors.as_ref()
    }

    fn format(data: &ComicInput) -> Option<String> {
        data.publisher.clone()
    }

    fn released_on(data: &ComicInput) -> Option<NaiveDate> {
        // A search says only the year.
        (data.published_on)
            .or_else(|| (data.start_year).and_then(|year| NaiveDate::from_ymd_opt(year, 1, 1)))
    }

    fn total(data: &ComicInput) -> Option<u32> {
        data.total()
    }

    fn counts(data: &ComicInput) -> Vec<(&'static str, Option<u32>)> {
        vec![("Edições publicadas", data.issues)]
    }

    fn set_counts(data: &mut ComicInput, counts: &[Option<u32>]) {
        if let [issues] = *counts {
            data.issues = issues;
        }
    }

    // Comic Vine does not say which ones ended: the backend can only tell by the last issue.
    fn is_ongoing(data: &ComicInput) -> Option<bool> {
        Some(data.is_ongoing)
    }

    fn set_ongoing(data: &mut ComicInput, is_ongoing: bool) {
        data.is_ongoing = is_ongoing;
    }

    fn details(data: &ComicInput) -> Vec<String> {
        [
            data.publisher.clone(),
            data.start_year.map(|year| year.to_string()),
            issues(data),
            data.authors.clone(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn facts(data: &ComicInput) -> Vec<(&'static str, String)> {
        let published = (data.published_on.map(format::date))
            .or_else(|| data.start_year.map(|year| year.to_string()));
        [
            ("Editora", data.publisher.clone()),
            ("Edições", issues(data)),
            (
                "Situação",
                // Of what was typed by its name alone nothing is known.
                (data.issues.is_some() || data.is_ongoing).then(|| {
                    match data.is_ongoing {
                        true => "Em publicação",
                        false => "Completo",
                    }
                    .to_owned()
                }),
            ),
            ("Publicação", published),
            ("Autores", data.authors.clone()),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect()
    }

    async fn create(api: Api, input: ComicInput) -> ApiResult<Self> {
        api.create_comic(input).await
    }

    async fn update(api: Api, id: i64, input: ComicInput) -> ApiResult<Self> {
        api.update_comic(id, input).await
    }

    async fn search(
        api: Api,
        source: MediaSource,
        query: String,
    ) -> ApiResult<Vec<(MediaSource, ComicInput)>> {
        let found = api.search_comics(query).await?;
        Ok((found.iter().map(|one| (source, one.input()))).collect())
    }

    async fn complete(api: Api, found: ComicInput) -> ComicInput {
        let Some(comicvine_id) = found.comicvine_id else {
            return found;
        };
        let Ok(whole) = api.comicvine_comic(comicvine_id).await else {
            return found;
        };
        // Where the user stands with it, and what they wrote, was said of what the search found.
        ComicInput {
            title: found.title,
            status: found.status,
            progress: found.progress,
            started_on: found.started_on,
            notes: found.notes,
            ..whole.input()
        }
    }

    async fn look_up(api: Api, source: MediaSource, id: i64) -> ApiResult<ComicInput> {
        let found = match source {
            MediaSource::ComicVine => api.comicvine_comic(id).await,
            MediaSource::Anilist | MediaSource::Mal => Err(ApiError::NotFound),
        };
        found.as_ref().map(ComicResult::input).map_err(Clone::clone)
    }

    async fn record(api: Api, entry: Option<i64>, work: i64, record: Record) -> ApiResult<Edit> {
        let input = ComicReadInput {
            comic_id: work,
            started_on: record.started_on,
            finished_on: record.finished_on,
            notes: record.notes,
            rating: record.rating,
        };
        match entry {
            Some(id) => api.update_comic_read(id, input).await.map(Edit::ComicRead),
            None => (api.create_comic_read(input).await).map(Edit::ComicReadCreated),
        }
    }

    async fn forget(api: Api, entry: i64) -> ApiResult<Edit> {
        api.delete_comic_read(entry).await?;
        Ok(Edit::ComicReadRemoved(entry))
    }

    fn remove(id: i64, window: &mut Window, cx: &mut App) {
        remove_comic(id, window, cx);
    }
}

fn issues(data: &ComicInput) -> Option<String> {
    (data.issues).map(|n| format::count(n as usize, "edição", "edições"))
}
