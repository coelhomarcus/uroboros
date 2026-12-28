//! Games as a grid of covers or as a list.

use std::{collections::HashMap, ops::Range, rc::Rc, time::Instant};

use chrono::{DateTime, Local, NaiveDate, Utc};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Icon, VirtualListScrollHandle, h_flex, scroll::ScrollableElement as _, v_flex, v_virtual_list,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{
    AccountList, FinishedEntry, Game, GameStatus, MediaKind, Platform, PlatformGame, RelatedWork,
};

use crate::{
    config::Layout,
    format,
    hint::Hint as _,
    motion,
    nav::MediaShelf,
    state::AppState,
    theme::{self, TypeScale as _, color},
    views::{
        media::{self, Input as _, Media, of_kind},
        platforms::Join,
        related,
        tile_menu::TileMenu,
        wish_dialog,
        wishlist::Wish,
    },
    widgets::{
        Shape, accent_outline, artwork, discount_badge, group_heading, placeholder, platform_icon,
        platform_tag, plus_badge, sheen, stars, status_badge, system_icon, system_tag, tag,
    },
};

mod cover;
mod flight;
mod wall;

pub use flight::flight;
pub use wall::{Group, Head, waiting_wall, wall};
// What the parts of the wall share.
use cover::*;
use flight::*;
use wall::*;

/// Space on each side of a screen.
pub const PAGE_PADDING: Pixels = px(24.);
/// Between the title of a group and its tiles, and between two groups.
const TITLE_GAP: Pixels = px(16.);
const GROUP_GAP: Pixels = px(32.);
/// What is said under a cover. The height is fixed because a page has to know where each line is without
/// building it.
const CARD_DETAILS: Pixels = px(20.);
/// Between the covers of a [`wall`], and from a cover to what is said under it.
const WALL_GAP: Pixels = px(14.);
const WALL_LINE_GAP: Pixels = px(16.);
const WALL_NOTE_GAP: Pixels = px(6.);
/// The stars under a cover.
const WALL_STAR: Pixels = px(13.);
/// The names of the columns of a list, with the line under them.
pub(super) const ROW_GAP: Pixels = px(5.);
const LIST_HEADING: Pixels = px(28.);
/// Two lines of text, for a picture that is shorter.
const ROW_TEXT: Pixels = px(46.);
const ROW_PADDING: Pixels = px(8.);
const LIST_COVER: Pixels = px(45.);
const COLUMN: Pixels = px(120.);

/// What a click on a tile opens.
#[derive(Clone)]
pub enum Opens {
    Game(i64),
    /// A wished game of an account that is not in the catalogue, so it has no page.
    Wish(Box<PlatformGame>),
    Media(MediaKind, i64),
    /// What is not in the catalogue, on the site that describes it.
    Site(String),
}

impl Opens {
    pub fn wish(wish: &Wish) -> Self {
        match (wish.game, wish.copies.first()) {
            (None, Some(copy)) => Self::Wish(Box::new((*copy).clone())),
            (game, _) => Self::Game(game.map(|game| game.id).unwrap_or_default()),
        }
    }

    pub fn open(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Game(id) => AppState::open_game(*id, cx),
            Self::Wish(game) => wish_dialog::open((**game).clone(), window, cx),
            Self::Media(kind, id) => of_kind!(*kind, M => AppState::navigate(M::page(*id), cx)),
            Self::Site(url) => cx.open_url(url),
        }
    }
}

/// What one tile shows, copied out of the state so rendering can load images.
#[derive(Clone)]
pub struct Tile {
    /// Unique on the screen. A game finished twice has two tiles, or three if it is being replayed.
    key: ElementId,
    opens: Opens,
    shape: Shape,
    pub title: String,
    developer: Option<String>,
    cover_url: Option<String>,
    cover_explicit: bool,
    system: Option<String>,
    /// Percent off right now, on Steam or in the store the tile is of.
    discount: Option<u8>,
    details: Details,
    /// What a right click offers.
    menu: TileMenu,
}

#[derive(Clone)]
enum Details {
    Finished {
        on: Option<NaiveDate>,
        days: Option<i64>,
        rating: Option<u8>,
        /// 2 for the second time, and so on.
        time: usize,
    },
    /// A game of the backlog, where the status goes without saying.
    ToPlay {
        /// How long the story takes.
        time: Option<String>,
        released: Option<NaiveDate>,
    },
    /// A game of the diary and where the user stands with it.
    Standing {
        status: Option<GameStatus>,
        /// When it was last finished and the rating it got.
        finish: Option<(Option<NaiveDate>, Option<u8>)>,
        /// The shelf it is on is not the one on screen, so its cover says which.
        is_named: bool,
    },
    Wished {
        price: Option<String>,
        /// Before the discount, when there is one.
        was: Option<String>,
        /// For one not out yet, as precise as the store says.
        release: Option<String>,
        /// When it was first wished for, where that is known.
        since: Option<NaiveDate>,
        /// The accounts on whose wishlist it is. None when only the catalogue wishes for it.
        on: Vec<Platform>,
        /// Where the user already has it.
        owned: Option<String>,
        /// What PlayStation Plus gives of it, such as "PS Plus Extra".
        plus: Option<String>,
    },
    /// An anime, a manga or a comic and where the user stands with it.
    Media {
        medium: Medium,
        shelf: Option<Shelf>,
        /// The episodes or chapters seen this time, and how many there are.
        progress: u32,
        total: Option<u32>,
        /// A light novel counted by volume.
        by_volume: bool,
        /// When it was last seen to its end and the rating it got.
        done: Option<(Option<NaiveDate>, Option<u8>)>,
        /// The shelf it is on is not the one on screen, so its cover says which.
        is_named: bool,
    },
    /// A game of an account, on its page.
    Account {
        /// What the account says of it: "10 h", "Lendo".
        state: String,
        /// The one thing more there is room for over the cover.
        more: Option<String>,
        /// When it was last played, or finished, or put there.
        on: Option<NaiveDate>,
        /// "64%", "8/10".
        score: Option<String>,
        is_in_catalogue: bool,
        join: Option<Join>,
        id: (Platform, String),
    },
    /// An anime or a manga tied to the one whose page shows it.
    Related {
        work: Box<RelatedWork>,
        /// Where the user stands with one of the catalogue.
        shelf: Option<Shelf>,
        /// The user has just asked for it.
        is_adding: bool,
    },
    /// One time an anime, a manga or a comic was seen to its end.
    Done {
        medium: Medium,
        on: Option<NaiveDate>,
        days: Option<i64>,
        rating: Option<u8>,
        /// 2 for the second time, and so on.
        time: usize,
    },
}

/// What counts what was seen of it: episodes, chapters or issues.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Medium {
    Anime,
    Manga,
    Comic,
    Film,
    Series,
}

impl From<MediaKind> for Medium {
    fn from(kind: MediaKind) -> Self {
        match kind {
            MediaKind::Anime => Self::Anime,
            MediaKind::Manga => Self::Manga,
            MediaKind::Comic => Self::Comic,
            MediaKind::Film => Self::Film,
            MediaKind::Series => Self::Series,
        }
    }
}

impl Medium {
    fn noun(self) -> (IconName, &'static str) {
        match self {
            Self::Anime => (IconName::Tv, "Anime"),
            Self::Manga => (IconName::BookOpen, "Mangá"),
            Self::Comic => (IconName::BookImage, "Quadrinho"),
            Self::Film => (IconName::Film, "Filme"),
            Self::Series => (IconName::MonitorPlay, "Série"),
        }
    }

    /// Seen to its end.
    fn done(self) -> &'static str {
        match self {
            Self::Anime | Self::Film => "Assistido",
            Self::Series => "Assistida",
            Self::Manga | Self::Comic => "Lido",
        }
    }

    /// What [`Media::format`] says of it.
    fn kind(self) -> &'static str {
        match self {
            Self::Anime | Self::Manga => "Formato",
            Self::Comic => "Editora",
            Self::Film => "Produção",
            Self::Series => "Canal",
        }
    }

    /// What it is counted by. `None` of a film, which has nothing to count.
    fn parts(self) -> Option<&'static str> {
        match self {
            Self::Anime | Self::Series => Some("Episódios"),
            Self::Manga => Some("Capítulos"),
            Self::Comic => Some("Edições"),
            Self::Film => None,
        }
    }

    fn done_on(self) -> &'static str {
        match self {
            Self::Anime | Self::Film => "Assistido em",
            Self::Series => "Assistida em",
            Self::Manga | Self::Comic => "Lido em",
        }
    }
}

/// The shelf an anime, a manga or a comic is on, as its cover shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shelf {
    pub icon: IconName,
    pub tint: Hsla,
    pub label: &'static str,
    /// Being watched or read, which says how far it got before anything else.
    pub is_current: bool,
}

impl Shelf {
    fn badge(self) -> Div {
        h_flex()
            .flex_none()
            .gap_1p5()
            .text_step(theme::LABEL)
            .text_color(color(theme::TEXT))
            .child(Icon::new(self.icon).size(px(14.)).text_color(self.tint))
            .child(self.label)
    }
}

impl Tile {
    fn new(key: ElementId, game: &Game, system: Option<String>, details: Details) -> Self {
        Self {
            key,
            opens: Opens::Game(game.id),
            shape: Shape::Portrait,
            title: game.data.title.clone(),
            developer: game.data.developer.clone(),
            cover_url: game.data.cover_url.clone(),
            cover_explicit: game.data.cover_explicit,
            system,
            discount: None,
            details,
            menu: TileMenu::game(game.id),
        }
    }

    pub fn finished(entry: &FinishedEntry, game: &Game, time: usize) -> Self {
        let details = Details::Finished {
            on: entry.data.finished_on,
            days: format::duration(&entry.data),
            rating: entry.data.rating,
            time,
        };
        Self {
            menu: TileMenu::playthrough(game.id, entry.id),
            ..Self::new(
                ("playthrough", entry.id as u64).into(),
                game,
                entry.data.platform.clone(),
                details,
            )
        }
    }

    /// A game of the diary, with the last time it was finished. `is_named`: its cover says where the
    /// user stands with it.
    pub fn standing(game: &Game, finish: Option<&FinishedEntry>, is_named: bool) -> Self {
        let details = Details::Standing {
            status: game.data.status,
            finish: finish.map(|entry| (entry.data.finished_on, entry.data.rating)),
            is_named,
        };
        let key = ("game", game.id as u64).into();
        Self::new(key, game, game.data.platform.clone(), details)
    }

    /// A game of the backlog.
    pub fn to_play(game: &Game, state: &AppState) -> Self {
        let time = game.time_to_beat.as_ref().and_then(|time| time.main);
        let details = Details::ToPlay {
            time: time.map(format::hours),
            released: game.data.release_date,
        };
        let key = ("game", game.id as u64).into();
        Self {
            discount: state.discount(game),
            ..Self::new(key, game, game.data.platform.clone(), details)
        }
    }

    /// A wished game, with the wishlists it is on.
    pub fn wished(wish: &Wish, today: NaiveDate, state: &AppState) -> Self {
        let price = wish.price(state);
        let discount = wish.discount(state);
        let mut on: Vec<Platform> = wish.copies.iter().map(|copy| copy.platform).collect();
        on.dedup();
        let id = wish.game.map(|game| game.id);
        let (cover_url, cover_explicit) = wish.cover();
        let key = match wish.copies.first() {
            Some(copy) => format!("wish-{}-{}", copy.platform.as_str(), copy.external_id),
            None => format!("wish-{}", id.unwrap_or_default()),
        };
        Self {
            key: SharedString::from(key).into(),
            opens: Opens::wish(wish),
            // Most are covers of Steam, whose titles are often at the very top.
            shape: Shape::Tall,
            title: wish.title().to_owned(),
            developer: wish.game.and_then(|game| game.data.developer.clone()),
            cover_url: cover_url.map(str::to_owned),
            cover_explicit,
            system: None,
            discount,
            details: Details::Wished {
                price: price.map(|price| price.current_formatted.clone()),
                was: (price.filter(|_| discount.is_some()))
                    .map(|price| price.initial_formatted.clone()),
                release: wish
                    .coming(today)
                    .map(|release| format::until(release, today)),
                since: (wish.since()).map(|at| at.with_timezone(&Local).date_naive()),
                on,
                owned: wish.owned.clone(),
                plus: wish.plus(state),
            },
            menu: TileMenu::wished(id, &wish.copies),
        }
    }
}

impl Tile {
    /// A game of an account, with how it joins the catalogue at once.
    pub fn of_account(game: &PlatformGame, join: Option<Join>) -> Self {
        let id = (game.platform, game.external_id.clone());
        let day = |at: DateTime<Utc>| at.with_timezone(&Local).date_naive();
        let is_wished = game.list == AccountList::Wishlist;
        let state = match game.list {
            AccountList::Wishlist => "Desejado".to_owned(),
            AccountList::Playing => "Lendo".to_owned(),
            AccountList::Finished => "Terminado".to_owned(),
            AccountList::Paused => "Pausado".to_owned(),
            AccountList::Dropped => "Largado".to_owned(),
            AccountList::Library if game.platform == Platform::Vndb => "Na lista".to_owned(),
            AccountList::Library => format::playtime(game.playtime_minutes),
        };
        let (on, more) = match (game.last_played_at, game.finished_on, game.added_at) {
            (Some(at), ..) if !is_wished => (Some(day(at)), "Jogado em"),
            (_, Some(on), _) => (Some(on), "Fim em"),
            (.., Some(at)) => (Some(day(at)), "Desde"),
            _ => (None, ""),
        };
        let trophies = game.trophy_progress.map(|progress| format!("{progress}%"));
        Self {
            key: SharedString::from(format!("account-{}-{}", id.0.as_str(), id.1)).into(),
            opens: match game.game_id {
                Some(id) => Opens::Game(id),
                None => Opens::Wish(Box::new(game.clone())),
            },
            shape: Shape::of(game.platform),
            title: game.name.clone(),
            developer: game.shared.then(|| "Família Steam".to_owned()),
            cover_url: game.cover().map(str::to_owned),
            cover_explicit: game.cover_explicit(),
            system: (game.system.clone()).filter(|_| game.platform == Platform::Playstation),
            discount: None,
            details: Details::Account {
                state,
                more: on.map(|on| format!("{more} {}", format::date(on))),
                on,
                score: trophies.or_else(|| game.rating.map(|rating| format!("{rating}/10"))),
                is_in_catalogue: game.game_id.is_some(),
                join,
                id: id.clone(),
            },
            menu: TileMenu::account(game.game_id, id),
        }
    }

    /// What is tied to an anime or a manga. `mine` is the one of the catalogue it is, by its id, and
    /// where the user stands with it.
    pub fn related(work: RelatedWork, mine: Option<(i64, Shelf)>, is_adding: bool) -> Self {
        let kind = work.work.kind();
        let id = mine.map(|(id, _)| id);
        Self {
            key: ("related", work.anilist_id as u64).into(),
            opens: match id {
                Some(id) => Opens::Media(kind, id),
                None => Opens::Site(format!(
                    "https://anilist.co/{}/{}",
                    kind.as_str(),
                    work.anilist_id
                )),
            },
            shape: Shape::Poster,
            title: work.title.clone(),
            developer: None,
            cover_url: work.cover_url.clone(),
            cover_explicit: work.cover_explicit,
            system: None,
            discount: None,
            menu: id.map_or_else(TileMenu::default, |id| TileMenu::media(kind, id, None)),
            details: Details::Related {
                work: Box::new(work),
                shelf: mine.map(|(_, shelf)| shelf),
                is_adding,
            },
        }
    }

    /// Its cover alone, `width` wide, outside of a [`wall`].
    pub fn cover(self, width: Pixels, cx: &mut App) -> AnyElement {
        bare_cover(self, width, "", cx)
    }

    /// An anime, a manga or a comic of the catalogue, with the last time it was seen to its end. `is_named`:
    /// its cover says where the user stands with it.
    pub fn media<M: Media>(work: &M, latest: Option<&M::Entry>, is_named: bool) -> Self {
        let data = work.data();
        let shelf = data.shelf();
        let latest = latest.map(|entry| M::seen(entry));
        Self {
            details: Details::Media {
                medium: M::KIND.into(),
                shelf: (shelf != MediaShelf::NoStatus).then(|| media::stand::<M>(shelf)),
                progress: data.fields().progress,
                total: M::total(data),
                by_volume: M::counts_volumes(data),
                done: latest.map(|entry| (entry.finished_on, entry.rating)),
                is_named,
            },
            ..Self::of_media(work, None)
        }
    }

    /// One time an anime, a manga or a comic was seen to its end.
    pub fn seen<M: Media>(work: &M, entry: &M::Entry, time: usize) -> Self {
        let entry = M::seen(entry);
        Self {
            key: (M::TEXT.entry_key, entry.id as u64).into(),
            details: done(
                M::KIND.into(),
                entry.started_on,
                entry.finished_on,
                entry.rating,
                time,
            ),
            ..Self::of_media(work, Some(entry.id))
        }
    }

    fn of_media<M: Media>(work: &M, entry: Option<i64>) -> Self {
        let (id, input) = (work.id(), work.data());
        let data = input.fields();
        Self {
            key: (M::KIND.as_str(), id as u64).into(),
            opens: Opens::Media(M::KIND, id),
            shape: Shape::Poster,
            title: data.title.clone(),
            developer: M::by(input).cloned(),
            cover_url: data.cover_url.cloned(),
            cover_explicit: data.cover_explicit,
            // What it is takes the place of the system of a game.
            system: M::format(input),
            discount: None,
            details: done(M::KIND.into(), None, None, None, 1),
            menu: TileMenu::media(M::KIND, id, entry),
        }
    }
}

fn done(
    medium: Medium,
    started_on: Option<NaiveDate>,
    finished_on: Option<NaiveDate>,
    rating: Option<u8>,
    time: usize,
) -> Details {
    Details::Done {
        medium,
        on: finished_on,
        days: (started_on.zip(finished_on))
            .and_then(|(start, finish)| format::days_between(start, finish)),
        rating,
        time,
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::px;

    use super::{GROUP_GAP, Line, ROW_GAP, TITLE_GAP, WALL_LINE_GAP, lines};

    #[test]
    fn lays_groups_out_in_lines_of_cards() {
        let groups = [(Some("2026".into()), 3), (Some("2025".into()), 2)];
        assert_eq!(
            lines(&groups, Some(2)),
            [
                (Line::Title("2026".into(), 3), TITLE_GAP),
                (Line::Cards(0..2), WALL_LINE_GAP),
                (Line::Cards(2..3), GROUP_GAP),
                (Line::Title("2025".into(), 2), TITLE_GAP),
                (Line::Cards(3..5), GROUP_GAP),
                (Line::End, px(0.)),
            ]
        );
    }

    #[test]
    fn a_list_names_its_columns_in_each_group() {
        assert_eq!(
            lines(&[(Some("2026".into()), 2)], None),
            [
                (Line::Title("2026".into(), 2), TITLE_GAP),
                (Line::Columns(0), px(0.)),
                (Line::Row(0), ROW_GAP),
                (Line::Row(1), GROUP_GAP),
                (Line::End, px(0.)),
            ]
        );
        assert_eq!(
            lines(&[(None, 1)], None),
            [
                (Line::Columns(0), px(0.)),
                (Line::Row(0), GROUP_GAP),
                (Line::End, px(0.)),
            ]
        );
    }
}
