//! What the anime, the manga, the comics, the films and the series have in common. Their walls, their
//! pages and the dialogs that find and record them are written once, over [`Media`]; `anime.rs`,
//! `manga.rs`, `comics.rs`, `films.rs` and `series.rs` say what each has of its own.

use chrono::{DateTime, Local, NaiveDate, Utc};
use gpui_kit::assets::IconName;
use gpui_kit::component::WindowExt as _;
use gpui_kit::{App, Window};
use uroboros_shared::{GalleryOwner, Library, MediaKind, MediaSource};

use crate::{
    api::{Api, ApiResult, OnSites},
    edit::Edit,
    format,
    logos::Logo,
    nav::{Group, MediaShelf, Route},
    state::{AppState, change, save_media},
    theme, toast,
    views::tiles,
    widgets::{Shape, confirm_removal},
};

/// An anime, a manga, a comic, a film or a series of the catalogue.
pub trait Media: Clone + Send + Into<Edit> + 'static {
    /// What the user keeps of one, and what the sites say of it.
    type Input: Input;
    /// One time it was seen to its end.
    type Entry: Clone + Send + 'static;

    const KIND: MediaKind;
    const GROUP: Group;
    const TEXT: &'static Text;
    /// The page of every one of them.
    const HOME: Route;
    /// The sites that describe them, the one a search starts on first.
    const SOURCES: &'static [MediaSource];

    fn id(&self) -> i64;
    fn data(&self) -> &Self::Input;
    fn created_at(&self) -> DateTime<Utc>;
    fn updated_at(&self) -> DateTime<Utc>;

    fn all(library: &Library) -> &[Self];
    /// Every time one was seen to its end, the latest first.
    fn entries(library: &Library) -> &[Self::Entry];
    fn find(state: &AppState, id: i64) -> Option<&Self>;
    fn entries_of(state: &AppState, id: i64) -> Vec<Self::Entry>;
    fn seen(entry: &Self::Entry) -> Seen<'_>;

    fn on_shelf(shelf: MediaShelf) -> Route;
    fn page(id: i64) -> Route;
    fn owner(id: i64) -> GalleryOwner;

    /// Who made it.
    fn by(data: &Self::Input) -> Option<&String>;
    /// "TV", "Manhwa". Of what has one format only, who published or showed it, which says as much.
    fn format(data: &Self::Input) -> Option<String>;
    /// When it first came out.
    fn released_on(data: &Self::Input) -> Option<NaiveDate>;
    /// How many episodes, chapters or issues there are, or volumes when those are what is counted.
    fn total(data: &Self::Input) -> Option<u32>;
    /// How many there are of each thing the user may put right, by its name. A film has nothing to
    /// count.
    fn counts(data: &Self::Input) -> Vec<(&'static str, Option<u32>)>;
    /// The same, back in their order.
    fn set_counts(data: &mut Self::Input, counts: &[Option<u32>]);
    /// Whether more are coming, for what a site does not surely say it of.
    fn is_ongoing(_: &Self::Input) -> Option<bool> {
        None
    }
    fn set_ongoing(_: &mut Self::Input, _: bool) {}
    fn counts_volumes(_: &Self::Input) -> bool {
        false
    }
    /// How long one is beside others, for the statistics: what it is counted by, unless its kind has
    /// something that says more.
    fn length(data: &Self::Input) -> Option<u32> {
        Self::total(data)
    }
    /// The season the user is in, and how far into it, when the count alone does not say.
    fn place(_: &Self::Input) -> Option<(u32, u32)> {
        None
    }
    /// What tells a result of the search from another of the same name.
    fn details(data: &Self::Input) -> Vec<String>;
    /// What it is, on its page: the name of each thing and what it is.
    fn facts(data: &Self::Input) -> Vec<(&'static str, String)>;

    fn create(api: Api, input: Self::Input) -> impl Future<Output = ApiResult<Self>> + Send;
    fn update(
        api: Api,
        id: i64,
        input: Self::Input,
    ) -> impl Future<Output = ApiResult<Self>> + Send;
    /// Those that may be the one searched for, each with the site it came from.
    fn search(
        api: Api,
        source: MediaSource,
        query: String,
    ) -> impl Future<Output = ApiResult<Vec<(MediaSource, Self::Input)>>> + Send;
    /// One a search found, with what the search leaves out, to be saved. What is there already is
    /// enough when the site does not answer.
    fn complete(_: Api, found: Self::Input) -> impl Future<Output = Self::Input> + Send {
        async { found }
    }
    /// What the site that describes one, by its ids, says of it now.
    fn look_up(api: Api, on: OnSites) -> impl Future<Output = ApiResult<Self::Input>> + Send;
    /// Records one time it was seen, or changes the record `entry`.
    fn record(
        api: Api,
        entry: Option<i64>,
        work: i64,
        record: Record,
    ) -> impl Future<Output = ApiResult<Edit>> + Send;
    /// Deletes the record of one time.
    fn forget(api: Api, entry: i64) -> impl Future<Output = ApiResult<Edit>> + Send;
    /// Takes it out of the catalogue, with a way back.
    fn remove(id: i64, window: &mut Window, cx: &mut App);
}

/// The fields every kind has, by the same names.
pub trait Input: Clone + Default + PartialEq + Send + 'static {
    fn fields(&self) -> Fields<'_>;
    fn fields_mut(&mut self) -> FieldsMut<'_>;
    /// Where the user stands with it.
    fn shelf(&self) -> MediaShelf;
    /// One seen to its end has no status: only its records say so.
    fn put_on(&mut self, shelf: MediaShelf);

    fn begin(&mut self, today: NaiveDate) {
        self.fields_mut().started_on.get_or_insert(today);
    }

    /// Keeps what the user said of `mine` in what a site says now: where they stand and what they
    /// wrote.
    fn keep(&mut self, mine: &Self, total: Option<u32>) {
        let kept = mine.fields();
        let fields = self.fields_mut();
        *fields.started_on = kept.started_on;
        *fields.notes = kept.notes.clone();
        if let Some(progress) = fields.progress {
            *progress = total.map_or(kept.progress, |total| kept.progress.min(total));
        }
        self.put_on(mine.shelf());
    }
}

#[derive(Clone, Copy)]
pub struct Fields<'a> {
    pub title: &'a String,
    pub title_romaji: Option<&'a String>,
    pub title_native: Option<&'a String>,
    pub cover_url: Option<&'a String>,
    pub cover_explicit: bool,
    pub banner_url: Option<&'a String>,
    pub summary: Option<&'a String>,
    pub genres: &'a [String],
    /// None of a film, which has nothing to count.
    pub progress: u32,
    pub started_on: Option<NaiveDate>,
    pub notes: &'a String,
    pub anilist_id: Option<i64>,
    pub mal_id: Option<i64>,
    pub comicvine_id: Option<i64>,
    pub tmdb_id: Option<i64>,
}

impl<'a> Fields<'a> {
    /// The title it has beside the one it goes by.
    pub fn other_title(&self) -> Option<&'a String> {
        self.title_romaji.or(self.title_native)
    }

    /// Whether a site describes it, not only the name the user typed.
    pub fn is_linked(&self) -> bool {
        self.source().is_some()
    }

    pub fn on_sites(&self) -> OnSites {
        OnSites {
            anilist_id: self.anilist_id,
            mal_id: self.mal_id,
            comicvine_id: self.comicvine_id,
            tmdb_id: self.tmdb_id,
        }
    }

    /// The site that describes it, and what it is there.
    pub fn source(&self) -> Option<(MediaSource, i64)> {
        self.on_sites().source()
    }
}

pub struct FieldsMut<'a> {
    pub title: &'a mut String,
    pub cover_url: &'a mut Option<String>,
    pub cover_explicit: &'a mut bool,
    pub banner_url: &'a mut Option<String>,
    pub summary: &'a mut Option<String>,
    pub progress: Option<&'a mut u32>,
    pub started_on: &'a mut Option<NaiveDate>,
    pub notes: &'a mut String,
}

/// One time something was seen to its end, as every kind records it.
#[derive(Clone, Copy)]
pub struct Seen<'a> {
    pub id: i64,
    /// What was seen.
    pub work: i64,
    pub started_on: Option<NaiveDate>,
    pub finished_on: Option<NaiveDate>,
    pub notes: &'a String,
    pub rating: Option<u8>,
}

impl Seen<'_> {
    pub fn record(&self) -> Record {
        Record {
            started_on: self.started_on,
            finished_on: self.finished_on,
            notes: self.notes.clone(),
            rating: self.rating,
        }
    }
}

/// When it was seen and how it went, as the user writes it.
#[derive(Clone, Default)]
pub struct Record {
    pub started_on: Option<NaiveDate>,
    pub finished_on: Option<NaiveDate>,
    pub notes: String,
    pub rating: Option<u8>,
}

/// What the screens say of each kind, where its name is not enough.
pub struct Text {
    /// The name of one, to begin a sentence with.
    pub name: &'static str,
    /// One seen to its end.
    pub done: &'static str,
    /// Beside the search of its wall, and of the dialog that adds one.
    pub search: &'static str,
    pub name_it: &'static str,
    /// What a search finds.
    pub finds: &'static str,
    pub no_catalogue: &'static str,
    /// How one enters the shelf of those seen to their end.
    pub how_done: &'static str,
    pub never_done: &'static str,
    /// The button that records it again, and the one that begins it again.
    pub done_again: &'static str,
    pub begin_again: &'static str,
    /// The records of one, one and more than one.
    pub records: (&'static str, &'static str),
    /// Where what the user thought of it goes.
    pub thoughts: &'static str,
    /// Being seen now.
    pub current: IconName,
    pub sorts: Sorts,
    /// Of the cover of one time it was seen, on the wall.
    pub entry_key: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Added,
    /// The latest changed first: the episode counted last, on the shelf of those being seen.
    Updated,
    Title,
    /// When it first came out, the latest first.
    Released,
    /// The latest seen to its end first, under their years on the shelf of those; those never
    /// finished, or with no date, after them by name. The order every shelf starts in.
    Done,
    Rating,
}

pub type SortOption = (Sort, &'static str, IconName);

/// The orders of each shelf, the first of each the one it starts in.
pub struct Sorts {
    every: [SortOption; 5],
    current: [SortOption; 4],
    done: [SortOption; 3],
    others: [SortOption; 4],
}

impl Sorts {
    pub const fn new(done: &'static str, released: &'static str, current: IconName) -> Self {
        let done = (Sort::Done, done, IconName::CircleCheck);
        let added = (Sort::Added, "Adicionados por último", IconName::Plus);
        let updated = (Sort::Updated, "Atualizados por último", current);
        let rating = (Sort::Rating, "Maior nota", IconName::Star);
        let title = (Sort::Title, "Título", IconName::ArrowDownAZ);
        let released = (Sort::Released, released, IconName::CalendarDays);
        Self {
            every: [done, added, rating, title, released],
            current: [done, updated, added, title],
            done: [done, rating, title],
            others: [done, added, title, released],
        }
    }

    pub fn of(&self, shelf: Option<MediaShelf>) -> &[SortOption] {
        match shelf {
            None => &self.every,
            Some(MediaShelf::Current) => &self.current,
            Some(MediaShelf::Done) => &self.done,
            Some(_) => &self.others,
        }
    }
}

/// Runs `$body` with `$media` as the type of a [`MediaKind`], for what only knows which one it is.
macro_rules! of_kind {
    ($kind:expr, $media:ident => $body:expr) => {
        match $kind {
            ::uroboros_shared::MediaKind::Anime => {
                type $media = ::uroboros_shared::Anime;
                $body
            }
            ::uroboros_shared::MediaKind::Manga => {
                type $media = ::uroboros_shared::Manga;
                $body
            }
            ::uroboros_shared::MediaKind::Comic => {
                type $media = ::uroboros_shared::Comic;
                $body
            }
            ::uroboros_shared::MediaKind::Film => {
                type $media = ::uroboros_shared::Film;
                $body
            }
            ::uroboros_shared::MediaKind::Series => {
                type $media = ::uroboros_shared::Series;
                $body
            }
        }
    };
}
pub(super) use of_kind;

/// Reads and writes the fields every kind has by the same names, and the statuses that mean the same.
/// `$progress` is what counts how far the user got, left out of what has nothing to count, and `$own`
/// are those that not every one has.
macro_rules! input {
    (@read $of:tt) => { 0 };
    (@read $of:tt $progress:ident) => { $of.$progress };
    (@write $of:tt) => { None };
    (@write $of:tt $progress:ident) => { Some(&mut $of.$progress) };
    (
        $input:ty, $status:ident, $current:ident, $($progress:ident,)?
        |$data:ident| { $($own:tt)* }
    ) => {
        impl $crate::views::media::Input for $input {
            fn fields(&self) -> $crate::views::media::Fields<'_> {
                let $data = self;
                $crate::views::media::Fields {
                    title: &self.title,
                    cover_url: self.cover_url.as_ref(),
                    cover_explicit: self.cover_explicit,
                    banner_url: self.banner_url.as_ref(),
                    summary: self.summary.as_ref(),
                    progress: $crate::views::media::input!(@read self $($progress)?),
                    started_on: self.started_on,
                    notes: &self.notes,
                    $($own)*
                }
            }

            fn fields_mut(&mut self) -> $crate::views::media::FieldsMut<'_> {
                $crate::views::media::FieldsMut {
                    title: &mut self.title,
                    cover_url: &mut self.cover_url,
                    cover_explicit: &mut self.cover_explicit,
                    banner_url: &mut self.banner_url,
                    summary: &mut self.summary,
                    progress: $crate::views::media::input!(@write self $($progress)?),
                    started_on: &mut self.started_on,
                    notes: &mut self.notes,
                }
            }

            fn shelf(&self) -> $crate::nav::MediaShelf {
                use $crate::nav::MediaShelf;
                match self.status {
                    Some($status::$current) => MediaShelf::Current,
                    Some($status::Planning) => MediaShelf::Planning,
                    Some($status::Paused) => MediaShelf::Paused,
                    Some($status::Dropped) => MediaShelf::Dropped,
                    None => MediaShelf::NoStatus,
                }
            }

            fn put_on(&mut self, shelf: $crate::nav::MediaShelf) {
                use $crate::nav::MediaShelf;
                self.status = match shelf {
                    MediaShelf::Current => Some($status::$current),
                    MediaShelf::Planning => Some($status::Planning),
                    MediaShelf::Paused => Some($status::Paused),
                    MediaShelf::Dropped => Some($status::Dropped),
                    MediaShelf::Done | MediaShelf::NoStatus => None,
                };
            }
        }
    };
}
pub(super) use input;

/// Where one stands, on its cover, its page and the menus.
pub fn stand<M: Media>(shelf: MediaShelf) -> tiles::Shelf {
    tiles::Shelf {
        icon: match shelf {
            MediaShelf::Current => M::TEXT.current,
            MediaShelf::Done => IconName::CircleCheck,
            MediaShelf::Planning => IconName::Bookmark,
            MediaShelf::Paused => IconName::Pause,
            MediaShelf::Dropped => IconName::Ban,
            MediaShelf::NoStatus => IconName::CircleDashed,
        },
        tint: theme::media_shelf_color(shelf),
        label: match shelf {
            MediaShelf::Done => M::TEXT.done,
            MediaShelf::Paused => M::GROUP.agree("Pausado", "Pausada"),
            MediaShelf::Dropped => M::GROUP.agree("Abandonado", "Abandonada"),
            // The others are said the same of one and of many.
            _ => shelf.title(M::KIND),
        },
        is_current: shelf == MediaShelf::Current,
    }
}

/// The one of the catalogue a site describes, which may have been added from another site.
pub fn known<M: Media>(state: &AppState, on: OnSites) -> Option<&M> {
    let same = |mine: Option<i64>, other: Option<i64>| other.is_some() && mine == other;
    M::all(&state.library).iter().find(|work| {
        let mine = work.data().fields().on_sites();
        same(mine.anilist_id, on.anilist_id)
            || same(mine.mal_id, on.mal_id)
            || same(mine.comicvine_id, on.comicvine_id)
            || same(mine.tmdb_id, on.tmdb_id)
    })
}

/// The logo of a site, and its name.
pub fn site(source: MediaSource) -> (Logo, &'static str) {
    match source {
        MediaSource::Anilist => (Logo::AniList, "AniList"),
        MediaSource::Mal => (Logo::MyAnimeList, "MyAnimeList"),
        MediaSource::ComicVine => (Logo::ComicVine, "Comic Vine"),
        MediaSource::Tmdb => (Logo::Tmdb, "TMDB"),
    }
}

/// The sites of a kind, as the user reads them: "AniList ou no MyAnimeList".
pub fn sites<M: Media>() -> String {
    let names: Vec<_> = (M::SOURCES.iter().rev())
        .map(|source| site(*source).1)
        .collect();
    names.join(" ou no ")
}

/// Whether it goes by a name like the one searched for, in any of its titles.
pub fn is_found<M: Media>(work: &M, query: &str) -> bool {
    let data = work.data().fields();
    query.trim().is_empty()
        || [Some(data.title), data.title_romaji, data.title_native]
            .into_iter()
            .flatten()
            .any(|title| format::matches(title, query))
}

/// Its cover, for the toasts about it.
pub fn toast_cover(fields: &Fields) -> toast::Cover {
    toast::Cover {
        title: fields.title.into(),
        url: fields.cover_url.cloned(),
        explicit: fields.cover_explicit,
        shape: Shape::Poster,
    }
}

/// What a toast runs to put one back as `before`, the undo of a change to it.
pub fn undo<M: Media>(id: i64, before: M::Input) -> impl Fn(&mut Window, &mut App) + 'static {
    move |window, cx| {
        let before = before.clone();
        change(window, cx, "Alteração desfeita", move |api| async move {
            M::update(api, id, before)
                .await
                .map(|work| vec![work.into()])
        });
    }
}

/// Changes one as the user asked, and lets them take it back while the toast is there.
pub fn save<M: Media>(
    id: i64,
    input: M::Input,
    message: impl Into<toast::Message>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(before) = M::find(AppState::get(cx), id).map(|work| work.data().clone()) else {
        return;
    };
    let message = message.into();
    save_media(
        M::KIND,
        id,
        window,
        cx,
        move |api| M::update(api, id, input),
        move |result, window, cx| {
            if let Ok(saved) = result {
                AppState::global(cx).update(cx, |state, cx| state.apply(vec![saved.into()], cx));
                toast::success_with_undo(message, undo::<M>(id, before), window, cx);
            }
        },
    );
}

/// Puts one on another shelf.
pub fn put_on<M: Media>(id: i64, shelf: MediaShelf, window: &mut Window, cx: &mut App) {
    put_on_saying::<M>(id, shelf, "Situação atualizada", window, cx);
}

/// The same, with a `message` that says more of it: away from its page and its cover, nothing else
/// shows which one it was.
pub fn put_on_saying<M: Media>(
    id: i64,
    shelf: MediaShelf,
    message: impl Into<toast::Message>,
    window: &mut Window,
    cx: &mut App,
) {
    // What it is now: the menu was built before the last change came in.
    let Some(mut input) = M::find(AppState::get(cx), id).map(|work| work.data().clone()) else {
        return;
    };
    // One already begun was not begun today.
    if shelf == MediaShelf::Current && input.shelf() != shelf && input.fields().progress == 0 {
        input.begin(Local::now().date_naive());
    }
    input.put_on(shelf);
    save::<M>(id, input, message, window, cx);
}

/// Takes one out of the catalogue with what was recorded of it, once the user says so.
pub fn remove<M: Media>(id: i64, window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let Some(work) = M::find(state, id) else {
        return;
    };
    let (one, many) = M::TEXT.records;
    let lost = match M::entries_of(state, id).len() {
        0 => String::new(),
        n => format!(", junto com {}", format::count(n, one, many)),
    };
    confirm_removal(
        format!("Remover {}?", work.data().fields().title),
        format!("Sai do catálogo{lost}. Logo depois ainda dá para desfazer."),
        window,
        cx,
        move |window, cx| M::remove(id, window, cx),
    );
}

/// Closes the dialog one was found in, if any, and opens its page.
pub fn open_known<M: Media>(id: i64, window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        window.close_dialog(cx);
    }
    AppState::navigate(M::page(id), cx);
}

#[cfg(test)]
mod tests {
    use uroboros_shared::{Anime, AnimeInput, Comic, Film, Manga, MangaInput, Series};

    use super::{Input, Media, Sort, stand};
    use crate::nav::MediaShelf;

    fn every_shelf_is_kept_and_sorted<M: Media>() {
        for shelf in MediaShelf::CHOSEN {
            let mut input = M::Input::default();
            input.put_on(shelf);
            assert_eq!(input.shelf(), shelf);
        }
        // Having seen it is said by its records only.
        let mut input = M::Input::default();
        input.put_on(MediaShelf::Done);
        assert_eq!(input.shelf(), MediaShelf::NoStatus);
        for shelf in std::iter::once(None).chain(MediaShelf::ALL.map(Some)) {
            assert_eq!(M::TEXT.sorts.of(shelf)[0].0, Sort::Done);
        }
    }

    #[test]
    fn every_kind_keeps_the_shelf_it_is_put_on() {
        every_shelf_is_kept_and_sorted::<Anime>();
        every_shelf_is_kept_and_sorted::<Manga>();
        every_shelf_is_kept_and_sorted::<Comic>();
        every_shelf_is_kept_and_sorted::<Film>();
        every_shelf_is_kept_and_sorted::<Series>();
        assert_eq!(stand::<Anime>(MediaShelf::Current).label, "Assistindo");
        assert_eq!(stand::<Anime>(MediaShelf::Planning).label, "Quero assistir");
        assert_eq!(stand::<Manga>(MediaShelf::Current).label, "Lendo");
        assert_eq!(stand::<Manga>(MediaShelf::Done).label, "Lido");
        assert_eq!(stand::<Manga>(MediaShelf::Paused).label, "Pausado");
        assert_eq!(stand::<Comic>(MediaShelf::Done).label, "Lido");
        assert_eq!(stand::<Film>(MediaShelf::Done).label, "Assistido");
        assert_eq!(stand::<Film>(MediaShelf::Paused).label, "Pausado");
        assert_eq!(stand::<Series>(MediaShelf::Done).label, "Assistida");
        assert_eq!(stand::<Series>(MediaShelf::Paused).label, "Pausada");
    }

    #[test]
    fn what_the_user_said_stays_when_a_site_describes_it_again() {
        let mine = AnimeInput {
            notes: "Rever com calma".into(),
            progress: 30,
            started_on: "2026-01-05".parse().ok(),
            status: Some(uroboros_shared::AnimeStatus::Paused),
            ..AnimeInput::default()
        };
        let mut found = AnimeInput {
            title: "Frieren".into(),
            episodes: Some(28),
            ..AnimeInput::default()
        };
        found.keep(&mine, Some(28));
        // There are fewer episodes than were counted.
        assert_eq!((found.progress, found.title.as_str()), (28, "Frieren"));
        assert_eq!(found.notes, mine.notes);
        assert_eq!(found.started_on, mine.started_on);
        assert_eq!(found.status, mine.status);
        let mut unknown = MangaInput::default();
        let read = MangaInput {
            progress: 512,
            ..MangaInput::default()
        };
        unknown.keep(&read, None);
        assert_eq!(unknown.progress, 512);
    }
}
