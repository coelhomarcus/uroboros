//! Where the user is: the pages, the tabs at the top of the window that group them, the sections of
//! a tab that has more than one, and the way back through them.

use gpui_kit::assets::IconName;
use gpui_kit::{App, Global, ScrollHandle};
use uroboros_shared::{GalleryOwner, Game, GameStatus, MediaKind, Platform};

use crate::format;

/// How far down the first page of each tab is, so that a click on the tab that shows it can bring
/// it back to the top.
#[derive(Default)]
struct Scrolls(Vec<(Route, ScrollHandle)>);

impl Global for Scrolls {}

/// The scroll of the page `route`, the same every time it is asked for.
pub fn scroll_of(route: Route, cx: &mut App) -> ScrollHandle {
    let scrolls = &mut cx.default_global::<Scrolls>().0;
    if let Some((_, scroll)) = scrolls.iter().find(|(other, _)| *other == route) {
        return scroll.clone();
    }
    let scroll = ScrollHandle::new();
    scrolls.push((route, scroll.clone()));
    scroll
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    // Wishes: what the user wants to have one day. One page, and those of its games.
    /// What is wished for, in the accounts and in the catalogue, on one of its tabs.
    Wishlist(Wishes),
    /// The page of a game of the catalogue, opened from the wishes.
    Wished(i64),
    // Diary: what the user plays, wants to play and finished. One page, and those of its games.
    /// The whole catalogue, but for what is only wished for.
    Catalogue,
    Profile,
    /// Every image the user added, of games, anime, manga and comics, opened from the profile.
    Captures,
    /// Those of one of them, a section of its tab.
    Gallery(Group),
    /// The same page on one of its tabs.
    Shelf(Shelf),
    Game(i64),
    // Anime: what the user watches, wants to watch and watched. One page, and those of its anime.
    /// Every anime of the catalogue.
    Anime,
    /// The same page on one of its tabs.
    AnimeShelf(MediaShelf),
    /// The page of an anime of the catalogue.
    AnimePage(i64),
    // Manga: what the user reads, wants to read and read, light novels with them.
    Manga,
    MangaShelf(MediaShelf),
    MangaPage(i64),
    // Comics: the same, of what is read by the issue.
    Comics,
    ComicShelf(MediaShelf),
    ComicPage(i64),
    // Films and series: the same, of what is watched and is no anime, each apart.
    Films,
    FilmShelf(MediaShelf),
    FilmPage(i64),
    Series,
    SeriesShelf(MediaShelf),
    SeriesPage(i64),
    // Accounts.
    Platform(Platform),
    /// In none of the tabs: a button of its own opens it.
    Settings,
}

/// The tabs of the wishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wishes {
    All,
    OnSale,
    /// Not out yet.
    Upcoming,
}

impl Wishes {
    pub const ALL: [Self; 3] = [Self::All, Self::OnSale, Self::Upcoming];

    pub fn title(self) -> &'static str {
        match self {
            Self::All => "Todos",
            Self::OnSale => "Em promoção",
            Self::Upcoming => "Lançamentos",
        }
    }
}

/// Where a game of the diary stands. In the order of the tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    Playing,
    Ongoing,
    Finished,
    Backlog,
    Paused,
    Dropped,
    NoStatus,
}

impl Shelf {
    pub const ALL: [Self; 7] = [
        Self::Playing,
        Self::Ongoing,
        Self::Finished,
        Self::Backlog,
        Self::Paused,
        Self::Dropped,
        Self::NoStatus,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Playing => format::status_group(GameStatus::Playing),
            Self::Ongoing => format::status_group(GameStatus::Ongoing),
            Self::Backlog => format::status_group(GameStatus::Backlog),
            Self::Paused => format::status_group(GameStatus::Paused),
            Self::Dropped => format::status_group(GameStatus::Dropped),
            Self::Finished => "Zerados",
            Self::NoStatus => "Sem situação",
        }
    }

    /// What a game added to this shelf starts as. A game enters "Zerados" through the diary, and
    /// nobody adds one to have no status.
    pub fn status(self) -> Option<GameStatus> {
        match self {
            Self::Playing => Some(GameStatus::Playing),
            Self::Ongoing => Some(GameStatus::Ongoing),
            Self::Backlog => Some(GameStatus::Backlog),
            Self::Paused => Some(GameStatus::Paused),
            Self::Dropped => Some(GameStatus::Dropped),
            Self::Finished | Self::NoStatus => None,
        }
    }

    /// Whether a game is here. One being replayed is on two shelves; one that is only wished for
    /// is on none, for it belongs to the wishes.
    pub fn holds(self, game: &Game, is_finished: bool) -> bool {
        match self {
            Self::Finished => is_finished,
            Self::NoStatus => game.data.status.is_none() && !is_finished,
            _ => game.data.status == self.status(),
        }
    }
}

/// Where an anime, a manga or a comic stands. In the order of the tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaShelf {
    /// Being watched or read.
    Current,
    /// Seen to its end, which its records say and not its status.
    Done,
    Planning,
    Paused,
    Dropped,
    NoStatus,
}

impl MediaShelf {
    pub const ALL: [Self; 6] = [
        Self::Current,
        Self::Done,
        Self::Planning,
        Self::Paused,
        Self::Dropped,
        Self::NoStatus,
    ];
    /// Those that are a status, which the user puts one on. One enters that of those seen to their
    /// end by being recorded there.
    pub const CHOSEN: [Self; 4] = [Self::Current, Self::Planning, Self::Paused, Self::Dropped];

    pub fn title(self, kind: MediaKind) -> &'static str {
        match (self, kind) {
            (Self::Current, MediaKind::Anime | MediaKind::Film | MediaKind::Series) => "Assistindo",
            (Self::Current, MediaKind::Manga | MediaKind::Comic) => "Lendo",
            (Self::Done, MediaKind::Anime | MediaKind::Film) => "Assistidos",
            (Self::Done, MediaKind::Series) => "Assistidas",
            (Self::Done, MediaKind::Manga | MediaKind::Comic) => "Lidos",
            (Self::Planning, MediaKind::Anime | MediaKind::Film | MediaKind::Series) => {
                "Quero assistir"
            }
            (Self::Planning, MediaKind::Manga | MediaKind::Comic) => "Quero ler",
            (Self::Paused, MediaKind::Series) => "Pausadas",
            (Self::Dropped, MediaKind::Series) => "Abandonadas",
            (Self::Paused, _) => "Pausados",
            (Self::Dropped, _) => "Abandonados",
            (Self::NoStatus, _) => "Sem situação",
        }
    }

    /// Whether one that `stands` there is here. One being seen again is on two shelves.
    pub fn holds(self, stands: Self, is_done: bool) -> bool {
        match self {
            Self::Done => is_done,
            Self::NoStatus => stands == Self::NoStatus && !is_done,
            _ => stands == self,
        }
    }
}

/// The parts of the app, named at the top of the window by medium.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Profile,
    Games,
    Anime,
    Manga,
    Comics,
    Films,
    Series,
    Accounts,
}

impl Tab {
    #[cfg(test)]
    pub const ALL: [Self; 8] = [
        Self::Profile,
        Self::Games,
        Self::Anime,
        Self::Manga,
        Self::Comics,
        Self::Films,
        Self::Series,
        Self::Accounts,
    ];

    /// Those named at the top. The accounts are looked at now and then, so they open from the
    /// menu of the user instead.
    pub const NAMED: [Self; 7] = [
        Self::Profile,
        Self::Games,
        Self::Anime,
        Self::Manga,
        Self::Comics,
        Self::Films,
        Self::Series,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Profile => "Perfil",
            Self::Games => "Jogos",
            Self::Anime => "Animes",
            Self::Manga => "Mangás",
            Self::Comics => "Quadrinhos",
            Self::Films => "Filmes",
            Self::Series => "Séries",
            Self::Accounts => "Contas",
        }
    }

    /// What its menu at the top offers, in order. Empty for a tab of one page.
    pub fn sections(self) -> &'static [Section] {
        match self {
            Self::Games => &[
                Section::Diary,
                Section::Wishes,
                Section::Gallery(Group::Games),
            ],
            Self::Anime => &[Section::Anime, Section::Gallery(Group::Anime)],
            Self::Manga => &[Section::Manga, Section::Gallery(Group::Manga)],
            Self::Comics => &[Section::Comics, Section::Gallery(Group::Comics)],
            Self::Films => &[Section::Films, Section::Gallery(Group::Films)],
            Self::Series => &[Section::Series, Section::Gallery(Group::Series)],
            Self::Profile | Self::Accounts => &[],
        }
    }

    /// The page it opens at.
    pub fn start(self) -> Route {
        match self {
            Self::Profile => Route::Profile,
            Self::Games => Section::Diary.start(),
            Self::Anime => Section::Anime.start(),
            Self::Manga => Section::Manga.start(),
            Self::Comics => Section::Comics.start(),
            Self::Films => Section::Films.start(),
            Self::Series => Section::Series.start(),
            Self::Accounts => Route::Platform(Platform::Steam),
        }
    }
}

/// What the catalogue holds, as the tabs of the app part it: for what is the same for all of them but
/// for which it is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Games,
    Anime,
    Manga,
    Comics,
    Films,
    Series,
}

impl Group {
    pub const ALL: [Self; 6] = [
        Self::Games,
        Self::Anime,
        Self::Manga,
        Self::Comics,
        Self::Films,
        Self::Series,
    ];

    pub fn of(owner: GalleryOwner) -> Self {
        match owner {
            GalleryOwner::Game(_) => Self::Games,
            GalleryOwner::Anime(_) => Self::Anime,
            GalleryOwner::Manga(_) => Self::Manga,
            GalleryOwner::Comic(_) => Self::Comics,
            GalleryOwner::Film(_) => Self::Films,
            GalleryOwner::Series(_) => Self::Series,
        }
    }

    /// One of them, and more than one.
    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Games => ("jogo", "jogos"),
            Self::Anime => ("anime", "animes"),
            Self::Manga => ("mangá", "mangás"),
            Self::Comics => ("quadrinho", "quadrinhos"),
            Self::Films => ("filme", "filmes"),
            Self::Series => ("série", "séries"),
        }
    }

    /// `masculine` or `feminine`, whichever agrees with its name.
    pub fn agree<T>(self, masculine: T, feminine: T) -> T {
        match self {
            Self::Series => feminine,
            _ => masculine,
        }
    }

    /// Those finished, one and more than one.
    pub fn done(self) -> (&'static str, &'static str) {
        match self {
            Self::Games => ("zerado", "zerados"),
            Self::Anime | Self::Films => ("assistido", "assistidos"),
            Self::Series => ("assistida", "assistidas"),
            Self::Manga | Self::Comics => ("lido", "lidos"),
        }
    }

    /// The same where they stand beside one another: more than one is read, and more than one watched.
    pub fn done_apart(self) -> (&'static str, &'static str) {
        match self {
            Self::Manga => ("mangá lido", "mangás lidos"),
            Self::Comics => ("quadrinho lido", "quadrinhos lidos"),
            Self::Anime => ("anime assistido", "animes assistidos"),
            Self::Films => ("filme assistido", "filmes assistidos"),
            Self::Series => ("série assistida", "séries assistidas"),
            Self::Games => self.done(),
        }
    }

    pub fn tab(self) -> Tab {
        match self {
            Self::Games => Tab::Games,
            Self::Anime => Tab::Anime,
            Self::Manga => Tab::Manga,
            Self::Comics => Tab::Comics,
            Self::Films => Tab::Films,
            Self::Series => Tab::Series,
        }
    }

    /// The kind of media it is. The games are none.
    pub fn kind(self) -> Option<MediaKind> {
        match self {
            Self::Games => None,
            Self::Anime => Some(MediaKind::Anime),
            Self::Manga => Some(MediaKind::Manga),
            Self::Comics => Some(MediaKind::Comic),
            Self::Films => Some(MediaKind::Film),
            Self::Series => Some(MediaKind::Series),
        }
    }

    pub fn label(self) -> &'static str {
        self.tab().label()
    }

    pub fn icon(self) -> IconName {
        match self {
            Self::Games => IconName::Gamepad2,
            Self::Anime => IconName::Tv,
            Self::Manga => IconName::BookOpen,
            Self::Comics => IconName::BookImage,
            Self::Films => IconName::Film,
            Self::Series => IconName::MonitorPlay,
        }
    }
}

/// The parts of the tabs that have more than one, chosen from the menu of each at the top. Each
/// keeps the page it was left at, as a tab does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// The library of the games; those of each kind of media follow.
    Diary,
    Anime,
    Manga,
    Comics,
    Films,
    Series,
    Wishes,
    Gallery(Group),
}

impl Section {
    fn tab(self) -> Tab {
        match self {
            Self::Diary | Self::Wishes => Tab::Games,
            Self::Anime => Tab::Anime,
            Self::Manga => Tab::Manga,
            Self::Comics => Tab::Comics,
            Self::Films => Tab::Films,
            Self::Series => Tab::Series,
            Self::Gallery(group) => group.tab(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Diary | Self::Anime | Self::Manga | Self::Comics | Self::Films | Self::Series => {
                "Biblioteca"
            }
            Self::Wishes => "Lista de desejos",
            Self::Gallery(_) => "Galeria",
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Self::Diary | Self::Anime | Self::Manga | Self::Comics | Self::Films | Self::Series => {
                IconName::LibraryBig
            }
            Self::Wishes => IconName::Heart,
            Self::Gallery(_) => IconName::Camera,
        }
    }

    /// The page it opens at.
    pub fn start(self) -> Route {
        match self {
            Self::Diary => Route::Catalogue,
            Self::Wishes => Route::Wishlist(Wishes::All),
            Self::Anime => Route::Anime,
            Self::Manga => Route::Manga,
            Self::Comics => Route::Comics,
            Self::Films => Route::Films,
            Self::Series => Route::Series,
            Self::Gallery(group) => Route::Gallery(group),
        }
    }
}

impl Route {
    pub fn tab(self) -> Option<Tab> {
        if let Some(section) = self.section() {
            return Some(section.tab());
        }
        Some(match self {
            Self::Profile | Self::Captures => Tab::Profile,
            Self::Platform(_) => Tab::Accounts,
            _ => return None,
        })
    }

    pub fn section(self) -> Option<Section> {
        Some(match self {
            Self::Wishlist(_) | Self::Wished(_) => Section::Wishes,
            Self::Gallery(group) => Section::Gallery(group),
            Self::Anime | Self::AnimeShelf(_) | Self::AnimePage(_) => Section::Anime,
            Self::Manga | Self::MangaShelf(_) | Self::MangaPage(_) => Section::Manga,
            Self::Comics | Self::ComicShelf(_) | Self::ComicPage(_) => Section::Comics,
            Self::Films | Self::FilmShelf(_) | Self::FilmPage(_) => Section::Films,
            Self::Series | Self::SeriesShelf(_) | Self::SeriesPage(_) => Section::Series,
            Self::Catalogue | Self::Shelf(_) | Self::Game(_) => Section::Diary,
            _ => return None,
        })
    }

    /// The page of one game, anime, manga or comic, which the arrows and Esc leave.
    pub fn is_page_of_one(self) -> bool {
        matches!(
            self,
            Self::Game(_)
                | Self::Wished(_)
                | Self::AnimePage(_)
                | Self::MangaPage(_)
                | Self::ComicPage(_)
                | Self::FilmPage(_)
                | Self::SeriesPage(_)
        )
    }

    /// The first page of the part of the app it is in: of its section, else of its tab.
    pub fn home(self) -> Option<Route> {
        (self.section().map(Section::start)).or(self.tab().map(Tab::start))
    }
}

/// Nobody goes back further than this.
const MAX_STEPS: usize = 50;

/// The pages behind and ahead of the current one, as a browser keeps them.
#[derive(Debug, Default)]
pub struct History {
    back: Vec<Route>,
    forward: Vec<Route>,
    /// The page each tab was left at, to return to it.
    left_at: Vec<(Tab, Route)>,
    /// The same for each section.
    section_left_at: Vec<(Section, Route)>,
}

impl History {
    /// The user left `from` for a page of their choice.
    pub fn leave(&mut self, from: Route) {
        self.forward.clear();
        self.back.push(from);
        if self.back.len() > MAX_STEPS {
            self.back.remove(0);
        }
        self.note(from);
    }

    /// The page before `current`, which becomes the one ahead.
    pub fn back(&mut self, current: Route) -> Option<Route> {
        let previous = self.back.pop()?;
        self.forward.push(current);
        self.note(current);
        Some(previous)
    }

    /// The page gone back from.
    pub fn forward(&mut self, current: Route) -> Option<Route> {
        let next = self.forward.pop()?;
        self.back.push(current);
        self.note(current);
        Some(next)
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Where a click on `tab` goes: the page it was left at, or, when it is already the current
    /// tab, the first page of the section in sight.
    pub fn target(&self, tab: Tab, current: Route) -> Route {
        if current.tab() == Some(tab) {
            return current.home().unwrap_or(tab.start());
        }
        self.left_at
            .iter()
            .find_map(|(other, route)| (*other == tab).then_some(*route))
            .unwrap_or(tab.start())
    }

    /// Where choosing `section` goes, as a tab does.
    pub fn section_target(&self, section: Section, current: Route) -> Route {
        if current.section() == Some(section) {
            return section.start();
        }
        self.section_left_at
            .iter()
            .find_map(|(other, route)| (*other == section).then_some(*route))
            .unwrap_or(section.start())
    }

    /// Takes out a page that has nothing to show any more. What is left never repeats the page it
    /// is next to.
    pub fn forget(&mut self, gone: Route, current: Route) {
        for steps in [&mut self.back, &mut self.forward] {
            steps.retain(|route| *route != gone);
            steps.dedup();
            while steps.last() == Some(&current) {
                steps.pop();
            }
        }
        self.left_at.retain(|(_, route)| *route != gone);
        self.section_left_at.retain(|(_, route)| *route != gone);
    }

    fn note(&mut self, route: Route) {
        if let Some(tab) = route.tab() {
            self.left_at.retain(|(other, _)| *other != tab);
            self.left_at.push((tab, route));
        }
        if let Some(section) = route.section() {
            self.section_left_at.retain(|(other, _)| *other != section);
            self.section_left_at.push((section, route));
        }
    }
}

#[cfg(test)]
mod tests {
    use uroboros_shared::Platform;

    use super::{Group, History, Route, Section, Tab, Wishes};

    #[test]
    fn goes_back_and_forward_until_another_page_is_chosen() {
        let mut history = History::default();
        let wishes = Route::Wishlist(Wishes::All);
        assert_eq!(history.back(wishes), None);
        history.leave(wishes);
        history.leave(Route::Catalogue);
        // Now at a game.
        assert_eq!(history.back(Route::Game(1)), Some(Route::Catalogue));
        assert_eq!(history.forward(Route::Catalogue), Some(Route::Game(1)));
        assert_eq!(history.back(Route::Game(1)), Some(Route::Catalogue));
        history.leave(Route::Catalogue);
        assert!(!history.can_go_forward());
        assert_eq!(history.back(Route::Settings), Some(Route::Catalogue));
    }

    #[test]
    fn returns_to_the_page_a_tab_was_left_at() {
        let mut history = History::default();
        let first = Route::Platform(Platform::Steam);
        assert_eq!(history.target(Tab::Accounts, Route::Catalogue), first);
        let other = Route::Platform(Platform::Vndb);
        history.leave(other);
        assert_eq!(history.target(Tab::Accounts, Route::Catalogue), other);
        assert_eq!(history.target(Tab::Accounts, other), first);
    }

    #[test]
    fn forgets_a_removed_game_and_the_steps_it_joined() {
        let mut history = History::default();
        history.leave(Route::Catalogue);
        history.leave(Route::Game(1));
        history.leave(Route::Catalogue);
        // At the game, which was then removed.
        history.forget(Route::Game(1), Route::Game(1));
        assert_eq!(history.back(Route::Game(1)), Some(Route::Catalogue));
        history.forget(Route::Game(1), Route::Catalogue);
        assert!(!history.can_go_forward());
        assert_eq!(history.back(Route::Catalogue), None);
        assert_eq!(
            history.target(Tab::Games, Route::Settings),
            Route::Catalogue
        );
    }

    #[test]
    fn profile_keeps_its_own_place_beside_the_games() {
        assert_eq!(
            Tab::NAMED,
            [
                Tab::Profile,
                Tab::Games,
                Tab::Anime,
                Tab::Manga,
                Tab::Comics,
                Tab::Films,
                Tab::Series
            ]
        );
        let mut history = History::default();
        let shelf = Route::Shelf(super::Shelf::Playing);
        history.leave(shelf);
        history.leave(Route::Profile);
        assert_eq!(history.target(Tab::Games, Route::Settings), shelf);
        assert_eq!(history.target(Tab::Profile, shelf), Route::Profile);
    }

    #[test]
    fn each_section_of_the_games_keeps_its_own_place() {
        let mut history = History::default();
        let shelf = Route::Shelf(super::Shelf::Backlog);
        let on_sale = Route::Wishlist(Wishes::OnSale);
        history.leave(shelf);
        history.leave(on_sale);
        history.leave(Route::Gallery(Group::Games));
        // Now in the profile.
        assert_eq!(
            history.target(Tab::Games, Route::Profile),
            Route::Gallery(Group::Games)
        );
        assert_eq!(
            history.section_target(Section::Diary, Route::Gallery(Group::Games)),
            shelf
        );
        assert_eq!(
            history.section_target(Section::Wishes, Route::Gallery(Group::Games)),
            on_sale
        );
        // In the section already, its first page.
        assert_eq!(
            history.section_target(Section::Wishes, on_sale),
            Route::Wishlist(Wishes::All)
        );
        // In the tab already, the first page of the section in sight.
        assert_eq!(
            history.target(Tab::Games, on_sale),
            Route::Wishlist(Wishes::All)
        );
        assert_eq!(history.target(Tab::Games, Route::Game(1)), Route::Catalogue);
    }

    #[test]
    fn a_section_starts_at_a_page_of_its_own() {
        for tab in Tab::ALL {
            for section in tab.sections() {
                assert_eq!(section.start().section(), Some(*section));
                assert_eq!(section.start().tab(), Some(tab));
            }
        }
        assert_eq!(Route::Wished(1).section(), Some(Section::Wishes));
        assert_eq!(Route::AnimePage(1).tab(), Some(Tab::Anime));
        assert_eq!(Route::AnimePage(1).home(), Some(Route::Anime));
        assert!(Route::AnimePage(1).is_page_of_one() && !Route::Anime.is_page_of_one());
        assert_eq!(Route::MangaPage(1).home(), Some(Route::Manga));
        assert!(Route::MangaPage(1).is_page_of_one());
        assert_eq!(Route::ComicPage(1).tab(), Some(Tab::Comics));
        assert_eq!(Route::ComicPage(1).home(), Some(Route::Comics));
        assert!(Route::ComicPage(1).is_page_of_one());
        assert_eq!(Route::FilmPage(1).home(), Some(Route::Films));
        assert!(Route::FilmPage(1).is_page_of_one());
        assert_eq!(Route::SeriesPage(1).home(), Some(Route::Series));
        assert!(Route::SeriesPage(1).is_page_of_one());
    }

    #[test]
    fn each_group_has_a_gallery_in_its_own_tab() {
        let mut history = History::default();
        for group in Group::ALL {
            let gallery = Route::Gallery(group);
            assert_eq!(gallery.tab(), Some(group.tab()));
            assert!(group.tab().sections().contains(&Section::Gallery(group)));
            history.leave(gallery);
        }
        // Each tab returns to its own, and the library is another section of it.
        let anime = Route::Gallery(Group::Anime);
        assert_eq!(history.target(Tab::Anime, Route::Profile), anime);
        assert_eq!(history.section_target(Section::Anime, anime), Route::Anime);
        // That of everything belongs to the profile, which leads back out of it.
        assert_eq!(Route::Captures.home(), Some(Route::Profile));
    }

    #[test]
    fn a_tab_starts_at_a_page_of_its_own() {
        for tab in Tab::ALL {
            assert_eq!(tab.start().tab(), Some(tab));
        }
    }
}
