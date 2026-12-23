//! Where the user is: the pages, the tabs at the top of the window that group them, the sections of
//! a tab that has more than one, and the way back through them.

use gpui_kit::assets::IconName;
use gpui_kit::{App, Global, ScrollHandle};
use uroboros_shared::{
    Anime, AnimeStatus, GalleryOwner, Game, GameStatus, Manga, MangaStatus, Platform,
};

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
    /// Every image the user added, of games, anime and manga together, opened from the profile.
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
    AnimeShelf(AnimeShelf),
    /// The page of an anime of the catalogue.
    AnimePage(i64),
    // Manga: what the user reads, wants to read and read, light novels with them.
    Manga,
    MangaShelf(MangaShelf),
    MangaPage(i64),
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

/// Where an anime stands. In the order of the tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimeShelf {
    Watching,
    Watched,
    Planning,
    Paused,
    Dropped,
    NoStatus,
}

impl AnimeShelf {
    pub const ALL: [Self; 6] = [
        Self::Watching,
        Self::Watched,
        Self::Planning,
        Self::Paused,
        Self::Dropped,
        Self::NoStatus,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Watching => "Assistindo",
            Self::Watched => "Assistidos",
            Self::Planning => "Quero assistir",
            Self::Paused => "Pausados",
            Self::Dropped => "Abandonados",
            Self::NoStatus => "Sem situação",
        }
    }

    /// What an anime added to this shelf starts as. One enters "Assistidos" by recording a watch,
    /// and nobody adds one to have no status.
    pub fn status(self) -> Option<AnimeStatus> {
        match self {
            Self::Watching => Some(AnimeStatus::Watching),
            Self::Planning => Some(AnimeStatus::Planning),
            Self::Paused => Some(AnimeStatus::Paused),
            Self::Dropped => Some(AnimeStatus::Dropped),
            Self::Watched | Self::NoStatus => None,
        }
    }

    /// Whether an anime is here. One being watched again is on two shelves.
    pub fn holds(self, anime: &Anime, is_watched: bool) -> bool {
        match self {
            Self::Watched => is_watched,
            Self::NoStatus => anime.data.status.is_none() && !is_watched,
            _ => anime.data.status == self.status(),
        }
    }
}

/// Where a manga stands. In the order of the tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MangaShelf {
    Reading,
    Read,
    Planning,
    Paused,
    Dropped,
    NoStatus,
}

impl MangaShelf {
    pub const ALL: [Self; 6] = [
        Self::Reading,
        Self::Read,
        Self::Planning,
        Self::Paused,
        Self::Dropped,
        Self::NoStatus,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Reading => "Lendo",
            Self::Read => "Lidos",
            Self::Planning => "Quero ler",
            Self::Paused => "Pausados",
            Self::Dropped => "Abandonados",
            Self::NoStatus => "Sem situação",
        }
    }

    /// What a manga added to this shelf starts as. One enters "Lidos" by recording a read.
    pub fn status(self) -> Option<MangaStatus> {
        match self {
            Self::Reading => Some(MangaStatus::Reading),
            Self::Planning => Some(MangaStatus::Planning),
            Self::Paused => Some(MangaStatus::Paused),
            Self::Dropped => Some(MangaStatus::Dropped),
            Self::Read | Self::NoStatus => None,
        }
    }

    /// Whether a manga is here. One being read again is on two shelves.
    pub fn holds(self, manga: &Manga, is_read: bool) -> bool {
        match self {
            Self::Read => is_read,
            Self::NoStatus => manga.data.status.is_none() && !is_read,
            _ => manga.data.status == self.status(),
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
    Accounts,
}

impl Tab {
    #[cfg(test)]
    pub const ALL: [Self; 5] = [
        Self::Profile,
        Self::Games,
        Self::Anime,
        Self::Manga,
        Self::Accounts,
    ];

    /// Those named at the top. The accounts are looked at now and then, so they open from an icon
    /// beside the gear instead.
    pub const NAMED: [Self; 4] = [Self::Profile, Self::Games, Self::Anime, Self::Manga];

    /// The walls of covers have the whole window.
    pub fn has_sidebar(self) -> bool {
        self == Self::Accounts
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Profile => "Perfil",
            Self::Games => "Jogos",
            Self::Anime => "Animes",
            Self::Manga => "Mangás",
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
            Self::Accounts => Route::Platform(Platform::Steam),
        }
    }
}

/// What the catalogue holds, as the tabs of the app part it: for what is the same for the three but
/// for which it is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Games,
    Anime,
    Manga,
}

impl Group {
    pub const ALL: [Self; 3] = [Self::Games, Self::Anime, Self::Manga];

    pub fn of(owner: GalleryOwner) -> Self {
        match owner {
            GalleryOwner::Game(_) => Self::Games,
            GalleryOwner::Anime(_) => Self::Anime,
            GalleryOwner::Manga(_) => Self::Manga,
        }
    }

    /// One of them, and more than one.
    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Games => ("jogo", "jogos"),
            Self::Anime => ("anime", "animes"),
            Self::Manga => ("mangá", "mangás"),
        }
    }

    /// Those finished, one and more than one.
    pub fn done(self) -> (&'static str, &'static str) {
        match self {
            Self::Games => ("zerado", "zerados"),
            Self::Anime => ("assistido", "assistidos"),
            Self::Manga => ("lido", "lidos"),
        }
    }

    pub fn tab(self) -> Tab {
        match self {
            Self::Games => Tab::Games,
            Self::Anime => Tab::Anime,
            Self::Manga => Tab::Manga,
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
        }
    }
}

/// The parts of the tabs that have more than one, chosen from the menu of each at the top. Each
/// keeps the page it was left at, as a tab does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// The library of the games; those of the anime and of the manga follow.
    Diary,
    Anime,
    Manga,
    Wishes,
    Gallery(Group),
}

impl Section {
    fn tab(self) -> Tab {
        match self {
            Self::Diary | Self::Wishes => Tab::Games,
            Self::Anime => Tab::Anime,
            Self::Manga => Tab::Manga,
            Self::Gallery(group) => group.tab(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Diary | Self::Anime | Self::Manga => "Biblioteca",
            Self::Wishes => "Lista de desejos",
            Self::Gallery(_) => "Galeria",
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Self::Diary | Self::Anime | Self::Manga => IconName::LibraryBig,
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
            Self::Catalogue | Self::Shelf(_) | Self::Game(_) => Section::Diary,
            _ => return None,
        })
    }

    /// The page of one game, anime or manga, which the arrows and Esc leave.
    pub fn is_page_of_one(self) -> bool {
        matches!(
            self,
            Self::Game(_) | Self::Wished(_) | Self::AnimePage(_) | Self::MangaPage(_)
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
            [Tab::Profile, Tab::Games, Tab::Anime, Tab::Manga]
        );
        assert!(!Tab::Games.has_sidebar() && !Tab::Anime.has_sidebar());
        assert!(!Tab::Manga.has_sidebar());
        let mut history = History::default();
        let shelf = Route::Shelf(super::Shelf::Playing);
        history.leave(shelf);
        history.leave(Route::Profile);
        assert_eq!(history.target(Tab::Games, Route::Settings), shelf);
        assert_eq!(history.target(Tab::Profile, shelf), Route::Profile);
        assert!(!Tab::Profile.has_sidebar());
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
