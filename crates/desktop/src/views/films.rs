//! The films, of what the screens they share with the anime, the manga, the comics and the series show
//! ([`super::media`]). One is seen or not: there is nothing to count. Every one is added by hand; the
//! site only describes them.

use chrono::{DateTime, Datelike as _, NaiveDate, Utc};
use gpui_kit::assets::IconName;
use gpui_kit::{App, Window};
use uroboros_shared::{
    Film, FilmInput, FilmResult, FilmStatus, FilmWatchEntry, FilmWatchInput, GalleryOwner, Library,
    MediaKind, MediaSource,
};

use super::media::{self, Media, Record, Seen, Sorts, Text};
use crate::{
    api::{Api, ApiError, ApiResult, OnSites},
    edit::Edit,
    format,
    nav::{Group, MediaShelf, Route},
    state::{AppState, remove_film},
};

media::input!(FilmInput, FilmStatus, Watching, |data| {
    title_romaji: None,
    // The original title: that is what is under the one it goes by.
    title_native: data.title_original.as_ref(),
    genres: &data.genres,
    anilist_id: None,
    mal_id: None,
    comicvine_id: None,
    tmdb_id: data.tmdb_id,
});

static TEXT: Text = Text {
    name: "Filme",
    done: "Assistido",
    search: "Buscar nos filmes",
    name_it: "Nome do filme",
    finds: "Procure pelo nome em português, ou pelo original.",
    no_catalogue: "Procure um filme, como Matrix, e diga onde está para você.",
    how_done: "Um filme entra aqui quando você marca como assistido.",
    never_done: "Você ainda não marcou como assistido.",
    done_again: "Assistiu de novo",
    begin_again: "Assistir novamente",
    records: ("registro", "registros"),
    thoughts: "O que achou? O final, os personagens, a trilha...",
    current: IconName::Play,
    sorts: Sorts::new("Assistidos por último", "Lançamento", IconName::Play),
    entry_key: "film-watch",
};

impl Media for Film {
    type Input = FilmInput;
    type Entry = FilmWatchEntry;

    const KIND: MediaKind = MediaKind::Film;
    const GROUP: Group = Group::Films;
    const TEXT: &'static Text = &TEXT;
    const HOME: Route = Route::Films;
    const SOURCES: &'static [MediaSource] = &[MediaSource::Tmdb];

    fn id(&self) -> i64 {
        self.id
    }

    fn data(&self) -> &FilmInput {
        &self.data
    }

    fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    fn all(library: &Library) -> &[Self] {
        &library.films
    }

    fn entries(library: &Library) -> &[FilmWatchEntry] {
        &library.film_watches
    }

    fn find(state: &AppState, id: i64) -> Option<&Self> {
        state.film(id)
    }

    fn entries_of(state: &AppState, id: i64) -> Vec<FilmWatchEntry> {
        state.film_watches_of(id).cloned().collect()
    }

    fn seen(entry: &FilmWatchEntry) -> Seen<'_> {
        let data = &entry.data;
        Seen {
            id: entry.id,
            work: data.film_id,
            started_on: data.started_on,
            finished_on: data.finished_on,
            notes: &data.notes,
            rating: data.rating,
        }
    }

    fn on_shelf(shelf: MediaShelf) -> Route {
        Route::FilmShelf(shelf)
    }

    fn page(id: i64) -> Route {
        Route::FilmPage(id)
    }

    fn owner(id: i64) -> GalleryOwner {
        GalleryOwner::Film(id)
    }

    fn by(data: &FilmInput) -> Option<&String> {
        data.directors.as_ref()
    }

    fn format(data: &FilmInput) -> Option<String> {
        data.studio.clone()
    }

    fn released_on(data: &FilmInput) -> Option<NaiveDate> {
        data.released_on
    }

    /// It is counted whole.
    fn total(_: &FilmInput) -> Option<u32> {
        Some(1)
    }

    fn counts(_: &FilmInput) -> Vec<(&'static str, Option<u32>)> {
        Vec::new()
    }

    fn set_counts(_: &mut FilmInput, _: &[Option<u32>]) {}

    /// In minutes: every film counts one.
    fn length(data: &FilmInput) -> Option<u32> {
        data.minutes
    }

    fn details(data: &FilmInput) -> Vec<String> {
        [
            data.released_on.map(|date| date.year().to_string()),
            data.directors.clone(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn facts(data: &FilmInput) -> Vec<(&'static str, String)> {
        [
            ("Lançamento", data.released_on.map(format::date)),
            ("Duração", data.minutes.map(format::runtime)),
            ("Direção", data.directors.clone()),
            ("Produção", data.studio.clone()),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect()
    }

    async fn create(api: Api, input: FilmInput) -> ApiResult<Self> {
        api.create_film(input).await
    }

    async fn update(api: Api, id: i64, input: FilmInput) -> ApiResult<Self> {
        api.update_film(id, input).await
    }

    async fn search(
        api: Api,
        source: MediaSource,
        query: String,
    ) -> ApiResult<Vec<(MediaSource, FilmInput)>> {
        let found = api.search_films(query).await?;
        Ok((found.iter().map(|one| (source, one.input()))).collect())
    }

    async fn complete(api: Api, found: FilmInput) -> FilmInput {
        let Some(tmdb_id) = found.tmdb_id else {
            return found;
        };
        let Ok(whole) = api.tmdb_film(tmdb_id).await else {
            return found;
        };
        // Where the user stands with it, and what they wrote, was said of what the search found.
        FilmInput {
            title: found.title,
            status: found.status,
            started_on: found.started_on,
            notes: found.notes,
            ..whole.input()
        }
    }

    async fn look_up(api: Api, on: OnSites) -> ApiResult<FilmInput> {
        let id = on.tmdb_id.ok_or(ApiError::NotFound)?;
        let found = api.tmdb_film(id).await?;
        Ok(FilmResult::input(&found))
    }

    async fn record(api: Api, entry: Option<i64>, work: i64, record: Record) -> ApiResult<Edit> {
        let input = FilmWatchInput {
            film_id: work,
            started_on: record.started_on,
            finished_on: record.finished_on,
            notes: record.notes,
            rating: record.rating,
        };
        match entry {
            Some(id) => api.update_film_watch(id, input).await.map(Edit::FilmWatch),
            None => (api.create_film_watch(input).await).map(Edit::FilmWatchCreated),
        }
    }

    async fn forget(api: Api, entry: i64) -> ApiResult<Edit> {
        api.delete_film_watch(entry).await?;
        Ok(Edit::FilmWatchRemoved(entry))
    }

    fn remove(id: i64, window: &mut Window, cx: &mut App) {
        remove_film(id, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{Film, FilmInput, Media};
    use crate::views::media::Input as _;

    #[test]
    fn a_film_has_nothing_to_count() {
        let mut data = FilmInput {
            title: "Matrix".into(),
            ..FilmInput::default()
        };
        assert_eq!(Film::total(&data), Some(1));
        assert!(Film::counts(&data).is_empty());
        assert_eq!(data.fields().progress, 0);
        assert!(data.fields_mut().progress.is_none());
        assert_eq!(Film::length(&data), None);
        data.minutes = Some(136);
        assert_eq!(Film::length(&data), Some(136));
        assert_eq!(Film::facts(&data), [("Duração", "2h 16min".to_owned())]);
    }
}
