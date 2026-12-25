//! What the anime and the manga have in common. Their walls, their pages and the dialogs that find
//! and record them are written once, over [`Media`]; `anime.rs` and `manga.rs` say what each has of
//! its own.

use chrono::{DateTime, Local, NaiveDate, Utc};
use gpui_kit::assets::IconName;
use gpui_kit::component::WindowExt as _;
use gpui_kit::{App, Window, px};
use uroboros_shared::{GalleryOwner, Library, MediaKind, MediaSource};

use crate::{
    api::{Api, ApiResult},
    edit::Edit,
    format,
    menu::{Menu, MenuItem},
    nav::{Group, MediaShelf, Route},
    state::{AppState, change, save_media},
    theme, toast,
    views::{media_count, tiles, watch_form::WatchForm},
    widgets::{Shape, confirm_removal},
};

/// An anime or a manga of the catalogue.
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
    /// "TV", "Manhwa".
    fn format(data: &Self::Input) -> Option<&'static str>;
    /// When it first came out.
    fn released_on(data: &Self::Input) -> Option<NaiveDate>;
    /// How many episodes or chapters there are, or volumes when those are what is counted.
    fn total(data: &Self::Input) -> Option<u32>;
    fn counts_volumes(_: &Self::Input) -> bool {
        false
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
    /// What a site says of one now.
    fn look_up(
        api: Api,
        source: MediaSource,
        id: i64,
    ) -> impl Future<Output = ApiResult<Self::Input>> + Send;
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

/// The fields both kinds have, by the same names.
pub trait Input: Clone + Default + Send + 'static {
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
        *fields.progress = total.map_or(kept.progress, |total| kept.progress.min(total));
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
    pub progress: u32,
    pub started_on: Option<NaiveDate>,
    pub notes: &'a String,
    pub anilist_id: Option<i64>,
    pub mal_id: Option<i64>,
}

impl<'a> Fields<'a> {
    /// The title it has beside the one it goes by.
    pub fn other_title(&self) -> Option<&'a String> {
        self.title_romaji.or(self.title_native)
    }

    /// Whether a site describes it, not only the name the user typed.
    pub fn is_linked(&self) -> bool {
        self.anilist_id.is_some() || self.mal_id.is_some()
    }
}

pub struct FieldsMut<'a> {
    pub title: &'a mut String,
    pub cover_url: &'a mut Option<String>,
    pub banner_url: &'a mut Option<String>,
    pub progress: &'a mut u32,
    pub started_on: &'a mut Option<NaiveDate>,
    pub notes: &'a mut String,
}

/// One time something was seen to its end, as both kinds record it.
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

/// Reads and writes the fields both kinds have by the same names, and the statuses that mean the
/// same.
macro_rules! input {
    ($input:ty, $status:ident, $current:ident) => {
        impl $crate::views::media::Input for $input {
            fn fields(&self) -> $crate::views::media::Fields<'_> {
                $crate::views::media::Fields {
                    title: &self.title,
                    title_romaji: self.title_romaji.as_ref(),
                    title_native: self.title_native.as_ref(),
                    cover_url: self.cover_url.as_ref(),
                    cover_explicit: self.cover_explicit,
                    banner_url: self.banner_url.as_ref(),
                    summary: self.summary.as_ref(),
                    genres: &self.genres,
                    progress: self.progress,
                    started_on: self.started_on,
                    notes: &self.notes,
                    anilist_id: self.anilist_id,
                    mal_id: self.mal_id,
                }
            }

            fn fields_mut(&mut self) -> $crate::views::media::FieldsMut<'_> {
                $crate::views::media::FieldsMut {
                    title: &mut self.title,
                    cover_url: &mut self.cover_url,
                    banner_url: &mut self.banner_url,
                    progress: &mut self.progress,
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
            MediaShelf::Paused => "Pausado",
            MediaShelf::Dropped => "Abandonado",
            // The others are said the same of one and of many.
            _ => shelf.title(M::KIND),
        },
        is_current: shelf == MediaShelf::Current,
    }
}

/// The one of the catalogue a site describes, which may have been added from the other site.
pub fn known<M: Media>(state: &AppState, anilist_id: i64, mal_id: Option<i64>) -> Option<&M> {
    M::all(&state.library).iter().find(|work| {
        let data = work.data().fields();
        data.anilist_id == Some(anilist_id) || (mal_id.is_some() && data.mal_id == mal_id)
    })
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

/// Changes one as the user asked and says so.
fn save<M: Media>(
    id: i64,
    input: M::Input,
    message: &'static str,
    window: &mut Window,
    cx: &mut App,
) {
    save_media(
        M::KIND,
        id,
        window,
        cx,
        move |api| M::update(api, id, input),
        move |result, window, cx| {
            if let Ok(saved) = result {
                toast::success(message, window, cx);
                AppState::global(cx).update(cx, |state, cx| state.apply(vec![saved.into()], cx));
            }
        },
    );
}

/// Puts one on another shelf.
pub fn put_on<M: Media>(id: i64, shelf: MediaShelf, window: &mut Window, cx: &mut App) {
    // What it is now: the menu was built before the last change came in.
    let Some(mut input) = M::find(AppState::get(cx), id).map(|work| work.data().clone()) else {
        return;
    };
    // One already begun was not begun today.
    if shelf == MediaShelf::Current && input.shelf() != shelf && input.fields().progress == 0 {
        input.begin(Local::now().date_naive());
    }
    input.put_on(shelf);
    save::<M>(id, input, "Situação atualizada", window, cx);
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
        format!(
            "O {} sai do catálogo{lost}. Logo depois ainda dá para desfazer.",
            M::GROUP.names().0
        ),
        window,
        cx,
        move |window, cx| M::remove(id, window, cx),
    );
}

/// What a right click on a cover offers. `entry` is the time it was seen the cover is of.
pub fn tile_menu<M: Media>(id: i64, entry: Option<i64>, cx: &App) -> Menu {
    let state = AppState::get(cx);
    let Some(work) = M::find(state, id).cloned() else {
        return Menu::new();
    };
    let entry = entry.and_then(|entry| {
        (M::entries(&state.library).iter()).find(|other| M::seen(other).id == entry)
    });
    let mut menu =
        Menu::new()
            .min_w(px(220.))
            .submenu(IconName::Layers, "Situação", shelf_menu(&work));
    menu = media_count::menu_items(menu, M::KIND, id, cx);
    if let Some(entry) = entry {
        menu = menu.submenu(IconName::Star, "Nota", rating_menu::<M>(M::seen(entry)));
    }
    menu.separator()
        .item(
            MenuItem::new(
                format!("Registrar {}", M::GROUP.done().0),
                IconName::CircleCheck,
            )
            .on_click(move |window, cx| WatchForm::open_new(&work, window, cx)),
        )
        .item(
            MenuItem::new("Remover do catálogo", IconName::Trash)
                .on_click(move |window, cx| remove::<M>(id, window, cx)),
        )
}

/// The shelves one can go to, with the one it is on checked.
pub fn shelf_menu<M: Media>(work: &M) -> Menu {
    let (id, current) = (work.id(), work.data().shelf());
    let item = |shelf: MediaShelf| {
        let stand = stand::<M>(shelf);
        MenuItem::new(stand.label, stand.icon)
            .checked(current == shelf)
            .on_click(move |window, cx| put_on::<M>(id, shelf, window, cx))
    };
    (MediaShelf::CHOSEN.into_iter())
        .fold(Menu::new(), |menu, shelf| menu.item(item(shelf)))
        .separator()
        .item(item(MediaShelf::NoStatus))
}

/// The ratings one time can have. It changes that record because the user asked.
fn rating_menu<M: Media>(seen: Seen) -> Menu {
    let item = |rating: Option<u8>| {
        let label = rating.map_or("Sem nota".to_owned(), |r| format!("{r} de 10"));
        let icon = rating.map_or(IconName::CircleDashed, |_| IconName::Star);
        let (id, work) = (seen.id, seen.work);
        let record = Record {
            rating,
            ..seen.record()
        };
        MenuItem::new(label, icon)
            .checked(seen.rating == rating)
            .on_click(move |window, cx| {
                let record = record.clone();
                change(window, cx, "Nota atualizada", move |api| async move {
                    M::record(api, Some(id), work, record)
                        .await
                        .map(|edit| vec![edit])
                });
            })
    };
    (1..=10)
        .rev()
        .fold(Menu::new(), |menu, rating| menu.item(item(Some(rating))))
        .separator()
        .item(item(None))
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
    use uroboros_shared::{Anime, AnimeInput, Manga, MangaInput};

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
    fn both_kinds_keep_the_shelf_they_are_put_on() {
        every_shelf_is_kept_and_sorted::<Anime>();
        every_shelf_is_kept_and_sorted::<Manga>();
        assert_eq!(stand::<Anime>(MediaShelf::Current).label, "Assistindo");
        assert_eq!(stand::<Anime>(MediaShelf::Planning).label, "Quero assistir");
        assert_eq!(stand::<Manga>(MediaShelf::Current).label, "Lendo");
        assert_eq!(stand::<Manga>(MediaShelf::Done).label, "Lido");
        assert_eq!(stand::<Manga>(MediaShelf::Paused).label, "Pausado");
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
