//! Games as a grid of covers or as a list.

use std::{collections::HashMap, ops::Range, rc::Rc, time::Instant};

use chrono::{Local, NaiveDate};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Icon, VirtualListScrollHandle, h_flex, scroll::ScrollableElement as _, v_flex, v_virtual_list,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{
    Anime, FinishedEntry, Game, GameStatus, Manga, Platform, PlatformGame, ReadEntry, WatchEntry,
};

use crate::{
    config::Layout,
    format,
    hint::Hint as _,
    motion,
    shell::page_width,
    state::AppState,
    theme::{self, TypeScale as _, color},
    views::{
        anime as anime_view, manga as manga_view, tile_menu::TileMenu, wish_dialog, wishlist::Wish,
    },
    widgets::{
        Shape, accent_outline, artwork, discount_badge, group_heading, placeholder, platform_icon,
        platform_tag, plus_badge, sheen, stars, status_badge, system_icon, system_tag, tag,
    },
};

mod cover;
mod flight;
mod wall;

pub use cover::skeleton;
pub use flight::flight;
pub use wall::{Group, Head, waiting_wall, wall};
// What the parts of the wall share.
use cover::*;
use flight::*;
use wall::*;

/// Space on each side of a screen.
pub const PAGE_PADDING: Pixels = px(32.);
pub const GRID_GAP: Pixels = px(18.);
/// Between two lines of cards, which end in text.
const LINE_GAP: Pixels = px(22.);
/// Between the title of a group and its tiles, and between two groups.
const TITLE_GAP: Pixels = px(16.);
const GROUP_GAP: Pixels = px(32.);
/// The text under a cover: the name, the details, and the space over them. These heights are fixed
/// because a page has to know where each line is without building it.
const CARD_NAME: Pixels = px(22.);
const CARD_DETAILS: Pixels = px(20.);
const CARD_GAP: Pixels = px(8.);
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
    Anime(i64),
    Manga(i64),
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
            Self::Anime(id) => AppState::navigate(crate::nav::Route::AnimePage(*id), cx),
            Self::Manga(id) => AppState::navigate(crate::nav::Route::MangaPage(*id), cx),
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
    /// An anime or a manga and where the user stands with it.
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
    /// One time an anime or a manga was seen to its end.
    Done {
        medium: Medium,
        on: Option<NaiveDate>,
        days: Option<i64>,
        rating: Option<u8>,
        /// 2 for the second time, and so on.
        time: usize,
    },
}

/// What counts what was seen of it, episodes or chapters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Medium {
    Anime,
    Manga,
}

impl Medium {
    fn noun(self) -> (IconName, &'static str) {
        match self {
            Self::Anime => (IconName::Tv, "Anime"),
            Self::Manga => (IconName::BookOpen, "Mangá"),
        }
    }

    /// Seen to its end.
    fn done(self) -> &'static str {
        match self {
            Self::Anime => "Assistido",
            Self::Manga => "Lido",
        }
    }

    fn columns(self) -> [&'static str; 2] {
        match self {
            Self::Anime => ["Episódios", "Assistido em"],
            Self::Manga => ["Capítulos", "Lido em"],
        }
    }
}

/// The shelf an anime or a manga is on, as its cover shows it.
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
    /// An anime of the catalogue, with the last time it was watched. `is_named`: its cover says where
    /// the user stands with it.
    pub fn anime(anime: &Anime, watch: Option<&WatchEntry>, is_named: bool) -> Self {
        let data = &anime.data;
        Self {
            key: ("anime", anime.id as u64).into(),
            opens: Opens::Anime(anime.id),
            details: Details::Media {
                medium: Medium::Anime,
                shelf: data.status.map(anime_view::shelf),
                progress: data.progress,
                total: data.episodes,
                by_volume: false,
                done: watch.map(|entry| (entry.data.finished_on, entry.data.rating)),
                is_named,
            },
            menu: TileMenu::anime(anime.id, None),
            ..Self::of_anime(anime)
        }
    }

    /// One time an anime was watched to its end.
    pub fn watched(entry: &WatchEntry, anime: &Anime, time: usize) -> Self {
        let data = &entry.data;
        Self {
            key: ("watch", entry.id as u64).into(),
            details: done(
                Medium::Anime,
                data.started_on,
                data.finished_on,
                data.rating,
                time,
            ),
            menu: TileMenu::anime(anime.id, Some(entry.id)),
            ..Self::of_anime(anime)
        }
    }

    fn of_anime(anime: &Anime) -> Self {
        let data = &anime.data;
        Self {
            key: ("anime", anime.id as u64).into(),
            opens: Opens::Anime(anime.id),
            shape: Shape::Portrait,
            title: data.title.clone(),
            developer: data.studio.clone(),
            cover_url: data.cover_url.clone(),
            cover_explicit: data.cover_explicit,
            // What it is takes the place of the system of a game.
            system: data.format.map(|f| format::anime_format(f).to_owned()),
            discount: None,
            details: done(Medium::Anime, None, None, None, 1),
            menu: TileMenu::default(),
        }
    }

    /// A manga of the catalogue, with the last time it was read.
    pub fn manga(manga: &Manga, read: Option<&ReadEntry>, is_named: bool) -> Self {
        let data = &manga.data;
        Self {
            details: Details::Media {
                medium: Medium::Manga,
                shelf: data.status.map(manga_view::shelf),
                progress: data.progress,
                total: data.total(),
                by_volume: data.counts_volumes(),
                done: read.map(|entry| (entry.data.finished_on, entry.data.rating)),
                is_named,
            },
            menu: TileMenu::manga(manga.id, None),
            ..Self::of_manga(manga)
        }
    }

    /// One time a manga was read to its end.
    pub fn read(entry: &ReadEntry, manga: &Manga, time: usize) -> Self {
        let data = &entry.data;
        Self {
            key: ("read", entry.id as u64).into(),
            details: done(
                Medium::Manga,
                data.started_on,
                data.finished_on,
                data.rating,
                time,
            ),
            menu: TileMenu::manga(manga.id, Some(entry.id)),
            ..Self::of_manga(manga)
        }
    }

    fn of_manga(manga: &Manga) -> Self {
        let data = &manga.data;
        Self {
            key: ("manga", manga.id as u64).into(),
            opens: Opens::Manga(manga.id),
            shape: Shape::Portrait,
            title: data.title.clone(),
            developer: data.authors.clone(),
            cover_url: data.cover_url.clone(),
            cover_explicit: data.cover_explicit,
            system: (data.format)
                .map(|f| format::manga_format(f, data.country.as_deref()).to_owned()),
            discount: None,
            details: done(Medium::Manga, None, None, None, 1),
            menu: TileMenu::default(),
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

/// Width of a screen without its padding.
pub fn content_width(window: &Window) -> Pixels {
    page_width(window) - PAGE_PADDING * 2.
}

/// How many cards fit side by side, and how wide they get to fill the line.
pub fn columns(shape: Shape, window: &Window) -> (usize, Pixels) {
    let available = content_width(window);
    let count = ((available + GRID_GAP) / (shape.min_card_width() + GRID_GAP))
        .floor()
        .max(1.);
    let width = (available + GRID_GAP) / count - GRID_GAP;
    (count as usize, width.floor())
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
