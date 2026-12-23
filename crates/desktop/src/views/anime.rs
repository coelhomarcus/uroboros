//! The anime: the whole catalogue of them on one page, as a wall of covers, laid out as the diary of
//! the games. Its tabs are the shelves. Every anime is added by hand; AniList only describes them.

use std::collections::HashMap;

use chrono::{Datelike as _, Local};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Icon, VirtualListScrollHandle, WindowExt as _, h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{Anime, AnimeInput, AnimeStatus, MediaKind, WatchEntry};

use crate::{
    edit::Edit,
    format,
    menu::{Menu, MenuItem},
    nav::{AnimeShelf, Route},
    state::{AppState, Phase, change, save_media, submit},
    toast,
    views::{
        add_anime::AddAnime,
        game_form::text_input,
        media_count, page_head,
        tiles::{self, Group, Head, PAGE_PADDING, Tile},
        watch_form::WatchForm,
    },
    widgets::{
        Button, Glassy as _, confirm_removal, empty_state, layout_toggle, sort_menu, tab, tab_bar,
    },
};

/// The shelf of an anime as its cover shows it.
pub fn shelf(status: AnimeStatus) -> tiles::Shelf {
    tiles::Shelf {
        icon: status_icon(status),
        tint: crate::theme::anime_status_color(status),
        label: format::anime_status(status),
        is_current: status == AnimeStatus::Watching,
    }
}

pub fn status_icon(status: AnimeStatus) -> IconName {
    match status {
        AnimeStatus::Watching => IconName::Play,
        AnimeStatus::Planning => IconName::Bookmark,
        AnimeStatus::Paused => IconName::Pause,
        AnimeStatus::Dropped => IconName::Ban,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    Added,
    /// The latest changed first: the episode counted last, on the shelf of those being watched.
    Updated,
    Title,
    /// When it first aired, the latest first.
    Aired,
    /// The latest watched to its end first, under their years on the shelf of those watched; those
    /// never finished, or with no date, after them by name. The order every shelf starts in.
    Watched,
    Rating,
}

type Sorts = &'static [(Sort, &'static str, IconName)];

const EVERY: Sorts = &[
    (
        Sort::Watched,
        "Assistidos por último",
        IconName::CircleCheck,
    ),
    (Sort::Added, "Adicionados por último", IconName::Plus),
    (Sort::Rating, "Maior nota", IconName::Star),
    (Sort::Title, "Título", IconName::ArrowDownAZ),
    (Sort::Aired, "Estreia", IconName::CalendarDays),
];
const WATCHING: Sorts = &[
    (
        Sort::Watched,
        "Assistidos por último",
        IconName::CircleCheck,
    ),
    (Sort::Updated, "Atualizados por último", IconName::Play),
    (Sort::Added, "Adicionados por último", IconName::Plus),
    (Sort::Title, "Título", IconName::ArrowDownAZ),
];
const WATCHED: Sorts = &[
    (
        Sort::Watched,
        "Assistidos por último",
        IconName::CircleCheck,
    ),
    (Sort::Rating, "Maior nota", IconName::Star),
    (Sort::Title, "Título", IconName::ArrowDownAZ),
];
const OTHERS: Sorts = &[
    (
        Sort::Watched,
        "Assistidos por último",
        IconName::CircleCheck,
    ),
    (Sort::Added, "Adicionados por último", IconName::Plus),
    (Sort::Title, "Título", IconName::ArrowDownAZ),
    (Sort::Aired, "Estreia", IconName::CalendarDays),
];

fn sorts_of(shelf: Option<AnimeShelf>) -> Sorts {
    match shelf {
        None => EVERY,
        Some(AnimeShelf::Watching) => WATCHING,
        Some(AnimeShelf::Watched) => WATCHED,
        Some(_) => OTHERS,
    }
}

pub struct AnimeView {
    search: Entity<InputState>,
    /// The order chosen for each shelf.
    sorts: Vec<(Option<AnimeShelf>, Sort)>,
    scroll: VirtualListScrollHandle,
    /// The shelf on screen, to start each one at its top.
    shown: Option<AnimeShelf>,
    _search_changed: Subscription,
}

impl AnimeView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = text_input("", "Buscar nos animes", window, cx);
        Self {
            _search_changed: cx.subscribe(&search, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.scroll.set_offset(Point::default());
                    cx.notify();
                }
            }),
            search,
            sorts: Vec::new(),
            scroll: crate::nav::scroll_of(Route::Anime, cx).into(),
            shown: None,
        }
    }

    fn sort_of(&self, shelf: Option<AnimeShelf>) -> Sort {
        let sorts = sorts_of(shelf);
        (self.sorts.iter())
            .find(|(other, _)| *other == shelf)
            .map(|(_, sort)| *sort)
            .filter(|sort| sorts.iter().any(|(other, _, _)| other == sort))
            .unwrap_or(sorts[0].0)
    }

    fn set_sort(&mut self, shelf: Option<AnimeShelf>, sort: Sort, cx: &mut Context<Self>) {
        self.sorts.retain(|(other, _)| *other != shelf);
        self.sorts.push((shelf, sort));
        cx.notify();
    }

    /// What is on screen, and how many each shelf has with the search, "Todos" first.
    fn shelve(
        &self,
        shelf: Option<AnimeShelf>,
        cx: &App,
    ) -> (Vec<Group>, Vec<(Option<AnimeShelf>, usize)>) {
        let state = AppState::get(cx);
        let query = self.search.read(cx).value();
        let found: Vec<&Anime> = (state.library.anime.iter())
            .filter(|anime| is_found(anime, &query))
            .collect();
        let watches = Watches::of(&state.library.watched);
        let holds = |shelf: AnimeShelf, anime: &Anime| {
            shelf.holds(anime, watches.latest.contains_key(&anime.id))
        };
        let by_id: HashMap<i64, &Anime> = found.iter().map(|anime| (anime.id, *anime)).collect();
        let watched: Vec<(&WatchEntry, &Anime)> = (state.library.watched.iter())
            .filter_map(|entry| Some((entry, *by_id.get(&entry.data.anime_id)?)))
            .collect();

        let mut counts = vec![(None, found.len())];
        counts.extend(AnimeShelf::ALL.map(|shelf| {
            let count = match shelf {
                // Each time counts here, as it has a cover of its own.
                AnimeShelf::Watched => watched.len(),
                _ => found.iter().filter(|anime| holds(shelf, anime)).count(),
            };
            (Some(shelf), count)
        }));

        let sort = self.sort_of(shelf);
        let groups = if shelf == Some(AnimeShelf::Watched) {
            watched_groups(watched, sort, &watches)
        } else {
            let mut shown: Vec<&Anime> = match shelf {
                None => found,
                Some(shelf) => found.into_iter().filter(|a| holds(shelf, a)).collect(),
            };
            sort_anime(&mut shown, sort, &watches);
            let tiles = (shown.into_iter())
                .map(|anime| {
                    let latest = watches.latest.get(&anime.id).copied();
                    Tile::anime(anime, latest, shelf.is_none())
                })
                .collect();
            vec![Group::untitled(tiles)]
        };
        let groups = (groups.into_iter())
            .filter(|group| !group.tiles.is_empty())
            .collect();
        (groups, counts)
    }

    /// The shelves of the anime and what orders them.
    fn head(
        &self,
        shelf: Option<AnimeShelf>,
        counts: &[(Option<AnimeShelf>, usize)],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let left = h_flex().flex_none().gap_2().child(
            div().w(px(230.)).child(
                Input::new(&self.search)
                    .prefix(Icon::new(IconName::Search).size_4())
                    .cleanable(true),
            ),
        );
        let view = cx.entity().downgrade();
        let right = h_flex()
            .flex_none()
            .gap_2()
            .child(sort_menu(
                sorts_of(shelf),
                self.sort_of(shelf),
                move |sort, cx| {
                    view.update(cx, |view, cx| view.set_sort(shelf, sort, cx))
                        .ok();
                },
            ))
            .child(layout_toggle(cx));
        page_head::layout(
            shelves(shelf, counts, cx),
            Some(action(cx)),
            page_head::filters(left, right),
        )
    }

    fn nothing(&self, shelf: Option<AnimeShelf>, cx: &mut Context<Self>) -> Div {
        let state = AppState::get(cx);
        if state.library.anime.is_empty() {
            return empty_state(
                IconName::Tv,
                "Nenhum anime ainda",
                "Procure um no AniList e diga onde ele está para você: assistindo, na fila ou já visto.",
            )
            .child(
                Button::new("add-first-anime")
                    .accented()
                    .mt_2()
                    .icon(IconName::Plus)
                    .label("Adicionar anime")
                    .on_click(|_, window, cx| AddAnime::open(None, window, cx)),
            );
        }
        if !self.search.read(cx).value().trim().is_empty() {
            return empty_state(
                IconName::Search,
                "Nada encontrado",
                "Nenhum anime daqui tem esse nome.",
            )
            .child(
                Button::new("clear-search")
                    .glassy()
                    .mt_2()
                    .label("Limpar busca")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.search
                            .update(cx, |input, cx| input.set_value("", window, cx));
                    })),
            );
        }
        let (title, text) = match shelf {
            Some(AnimeShelf::Watched) => (
                "Nenhum anime assistido",
                "Um anime entra aqui quando você registra que o assistiu até o fim, na página dele.",
            ),
            Some(shelf) => (
                shelf.title(),
                "Nenhum anime está aqui agora. A situação de um anime muda na página dele.",
            ),
            None => ("Nada aqui", ""),
        };
        empty_state(IconName::Tv, title, text)
    }
}

/// Whether an anime goes by a name like the one searched for, in any of its titles.
fn is_found(anime: &Anime, query: &str) -> bool {
    let data = &anime.data;
    query.trim().is_empty()
        || [
            Some(&data.title),
            data.title_romaji.as_ref(),
            data.title_native.as_ref(),
        ]
        .into_iter()
        .flatten()
        .any(|title| format::matches(title, query))
}

/// The watches of the catalogue: the latest of each anime, and which time each one was.
struct Watches<'a> {
    latest: HashMap<i64, &'a WatchEntry>,
    /// 2 for the second time an anime was watched, and so on, by the id of the watch.
    times: HashMap<i64, usize>,
}

impl<'a> Watches<'a> {
    /// `watched` comes the latest first.
    fn of(watched: &'a [WatchEntry]) -> Self {
        let mut latest = HashMap::new();
        for entry in watched {
            latest.entry(entry.data.anime_id).or_insert(entry);
        }
        let mut seen: HashMap<i64, usize> = HashMap::new();
        let times = (watched.iter().rev())
            .map(|entry| {
                let time = seen.entry(entry.data.anime_id).or_default();
                *time += 1;
                (entry.id, *time)
            })
            .collect();
        Self { latest, times }
    }

    fn rating(&self, anime: &Anime) -> Option<u8> {
        self.latest
            .get(&anime.id)
            .and_then(|entry| entry.data.rating)
    }
}

fn sort_anime(anime: &mut [&Anime], sort: Sort, watches: &Watches) {
    match sort {
        Sort::Added => anime.sort_by_key(|a| std::cmp::Reverse(a.created_at)),
        Sort::Updated => anime.sort_by_key(|a| std::cmp::Reverse(a.updated_at)),
        Sort::Title => anime.sort_by_cached_key(|a| format::fold(&a.data.title)),
        Sort::Aired => anime.sort_by_key(|a| std::cmp::Reverse(a.data.aired_on)),
        Sort::Rating => anime.sort_by_key(|a| std::cmp::Reverse(watches.rating(a))),
        Sort::Watched => anime.sort_by_cached_key(|a| {
            let on = watches.latest.get(&a.id).and_then(|e| e.data.finished_on);
            (
                on.is_none(),
                std::cmp::Reverse(on),
                format::fold(&a.data.title),
            )
        }),
    }
}

/// Every watch, under its year while they are in order of time.
fn watched_groups(
    mut watched: Vec<(&WatchEntry, &Anime)>,
    sort: Sort,
    watches: &Watches,
) -> Vec<Group> {
    match sort {
        Sort::Rating => watched.sort_by_key(|(entry, _)| std::cmp::Reverse(entry.data.rating)),
        Sort::Title => watched.sort_by_cached_key(|(_, anime)| format::fold(&anime.data.title)),
        // The latest first, as they come; those with no date, by name.
        Sort::Watched => watched.sort_by_cached_key(|(entry, anime)| {
            let on = entry.data.finished_on;
            let name = match on {
                Some(_) => String::new(),
                None => format::fold(&anime.data.title),
            };
            (on.is_none(), std::cmp::Reverse(on), name)
        }),
        _ => {}
    }
    let tile = |(entry, anime): (&WatchEntry, &Anime)| {
        let time = watches.times.get(&entry.id).copied().unwrap_or(1);
        Tile::watched(entry, anime, time)
    };
    if sort != Sort::Watched {
        return vec![Group::untitled(watched.into_iter().map(tile).collect())];
    }
    let mut years: Vec<(Option<i32>, Vec<Tile>)> = Vec::new();
    for pair in watched {
        let year = pair.0.data.finished_on.map(|on| on.year());
        match years.iter_mut().find(|(other, _)| *other == year) {
            Some((_, tiles)) => tiles.push(tile(pair)),
            None => years.push((year, vec![tile(pair)])),
        }
    }
    // Nobody remembers when, last.
    years.sort_by_key(|(year, _)| year.is_none());
    (years.into_iter())
        .map(|(year, tiles)| Group {
            title: Some(year.map_or("Sem data".into(), |year| year.to_string().into())),
            tiles,
        })
        .collect()
}

/// What the anime lead with, at the right of their tabs: adding one.
fn action(cx: &App) -> AnyElement {
    let is_ready = AppState::get(cx).phase == Phase::Ready;
    Button::new("add-anime")
        .accented()
        .icon(IconName::Plus)
        .label("Adicionar anime")
        .disabled(!is_ready)
        .on_click(|_, window, cx| {
            let shelf = match AppState::get(cx).route {
                Route::AnimeShelf(shelf) => Some(shelf),
                _ => None,
            };
            AddAnime::open(shelf, window, cx);
        })
        .into_any_element()
}

/// A tab for each shelf. Those few use are only there with something on them.
fn shelves(current: Option<AnimeShelf>, counts: &[(Option<AnimeShelf>, usize)], _: &App) -> Div {
    let mut active = None;
    let mut index = 0;
    let tabs: Vec<_> = (counts.iter())
        .filter_map(|&(shelf, count)| {
            let is_current = shelf == current;
            let is_rare = matches!(
                shelf,
                Some(AnimeShelf::Paused | AnimeShelf::Dropped | AnimeShelf::NoStatus)
            );
            if !is_current && is_rare && count == 0 {
                return None;
            }
            if is_current {
                active = Some(index);
            }
            index += 1;
            let title = shelf.map_or("Todos", AnimeShelf::title);
            let target = shelf.map_or(Route::Anime, Route::AnimeShelf);
            Some(
                tab(title, None, title, Some(count.to_string()), is_current)
                    .on_click(move |_, _, cx| AppState::navigate(target, cx)),
            )
        })
        .collect();
    tab_bar(active, tabs)
}

impl Render for AnimeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shelf = match AppState::get(cx).route {
            Route::AnimeShelf(shelf) => Some(shelf),
            _ => None,
        };
        if std::mem::replace(&mut self.shown, shelf) != shelf {
            self.scroll.set_offset(Point::default());
        }
        let (groups, counts) = self.shelve(shelf, cx);
        if groups.is_empty() {
            let head = self.head(shelf, &counts, cx);
            return v_flex()
                .size_full()
                .child(div().flex_none().px(PAGE_PADDING).child(head))
                .child(self.nothing(shelf, cx))
                .into_any_element();
        }
        let head = Head {
            query: self.search.read(cx).value(),
            height: page_head::height(1),
            gap: page_head::END,
            draw: Box::new(move |this: &mut Self, cx| this.head(shelf, &counts, cx)),
        };
        tiles::wall(cx.entity(), head, groups, &self.scroll, window, cx).into_any_element()
    }
}

/// Changes an anime as the user asked and says so.
pub fn save(id: i64, input: AnimeInput, message: &'static str, window: &mut Window, cx: &mut App) {
    save_media(
        MediaKind::Anime,
        id,
        window,
        cx,
        move |api| async move { api.update_anime(id, input).await },
        move |result, window, cx| {
            if let Ok(saved) = result {
                toast::success(message, window, cx);
                let edit = Edit::from(saved);
                AppState::global(cx).update(cx, |state, cx| state.apply(vec![edit], cx));
            }
        },
    );
}

/// Puts an anime on another shelf.
pub fn set_status(anime: &Anime, status: Option<AnimeStatus>, window: &mut Window, cx: &mut App) {
    // What it is now: the menu was built before the last change came in.
    let Some(anime) = AppState::get(cx).anime(anime.id).cloned() else {
        return;
    };
    let mut input = anime.data.clone();
    // One already begun was not begun today.
    if status == Some(AnimeStatus::Watching) && input.status != status && input.progress == 0 {
        input.started_on = input.started_on.or(Some(Local::now().date_naive()));
    }
    input.status = status;
    save(anime.id, input, "Situação atualizada", window, cx);
}

/// Takes an anime out of the catalogue with what was recorded of it, once the user says so.
pub fn remove(anime: &Anime, window: &mut Window, cx: &mut App) {
    let (id, title) = (anime.id, anime.data.title.clone());
    let watches = AppState::get(cx).watches_of(id).count();
    let lost = match watches {
        0 => String::new(),
        n => format!(
            " e {}",
            format::count(n, "registro de assistido", "registros de assistido")
        ),
    };
    confirm_removal(
        format!("Remover {title}?"),
        format!("O anime sai do catálogo{lost}. Não dá para desfazer."),
        window,
        cx,
        move |window, cx| {
            submit(
                window,
                cx,
                move |api| async move { api.delete_anime(id).await },
                move |result, window, cx| {
                    if result.is_ok() {
                        AppState::leave_anime(id, cx);
                        toast::success("Anime removido", window, cx);
                        AppState::global(cx).update(cx, |state, cx| {
                            state.apply(vec![Edit::AnimeRemoved(id)], cx)
                        });
                    }
                },
            );
        },
    );
}

/// What a right click on the cover of an anime offers.
pub fn tile_menu(id: i64, watch: Option<i64>, cx: &App) -> Menu {
    let state = AppState::get(cx);
    let Some(anime) = state.anime(id).cloned() else {
        return Menu::new();
    };
    let entry = watch.and_then(|watch| state.library.watched.iter().find(|e| e.id == watch));
    let mut menu =
        Menu::new()
            .min_w(px(220.))
            .submenu(IconName::Layers, "Situação", status_menu(&anime));
    menu = media_count::menu_items(menu, MediaKind::Anime, id, cx);
    if let Some(entry) = entry.cloned() {
        menu = menu.submenu(IconName::Star, "Nota", rating_menu(entry));
    }
    let (recorded, removed) = (anime.clone(), anime);
    menu.separator()
        .item(
            MenuItem::new("Registrar assistido", IconName::CircleCheck)
                .on_click(move |window, cx| WatchForm::open_new(&recorded, window, cx)),
        )
        .item(
            MenuItem::new("Remover do catálogo", IconName::Trash)
                .on_click(move |window, cx| remove(&removed, window, cx)),
        )
}

/// The shelves an anime can go to, with the one it is on checked.
pub fn status_menu(anime: &Anime) -> Menu {
    let item = |status: Option<AnimeStatus>| {
        let anime = anime.clone();
        let label = status.map_or("Sem situação", format::anime_status);
        let icon = status.map_or(IconName::CircleDashed, status_icon);
        MenuItem::new(label, icon)
            .checked(anime.data.status == status)
            .on_click(move |window, cx| set_status(&anime, status, window, cx))
    };
    (AnimeStatus::ALL.into_iter())
        .fold(Menu::new(), |menu, status| menu.item(item(Some(status))))
        .separator()
        .item(item(None))
}

/// The ratings a watch can have. It changes that watch because the user asked.
fn rating_menu(entry: WatchEntry) -> Menu {
    let item = |rating: Option<u8>| {
        let label = rating.map_or("Sem nota".to_owned(), |r| format!("{r} de 10"));
        let icon = rating.map_or(IconName::CircleDashed, |_| IconName::Star);
        let (id, mut input) = (entry.id, entry.data.clone());
        input.rating = rating;
        MenuItem::new(label, icon)
            .checked(entry.data.rating == rating)
            .on_click(move |window, cx| {
                let input = input.clone();
                change(window, cx, "Nota atualizada", move |api| async move {
                    api.update_watch(id, input).await
                });
            })
    };
    (1..=10)
        .rev()
        .fold(Menu::new(), |menu, rating| menu.item(item(Some(rating))))
        .separator()
        .item(item(None))
}

/// Closes the dialog the anime was found in, if any, and opens its page.
pub fn open_known(id: i64, window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        window.close_dialog(cx);
    }
    AppState::navigate(Route::AnimePage(id), cx);
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, NaiveDate};
    use uroboros_shared::{Anime, AnimeInput, WatchEntry, WatchInput};

    use super::{Sort, Watches, is_found, sort_anime, sorts_of};
    use crate::nav::AnimeShelf;

    fn watch(id: i64, anime_id: i64, day: u32) -> WatchEntry {
        WatchEntry {
            id,
            data: WatchInput {
                anime_id,
                finished_on: NaiveDate::from_ymd_opt(2026, 1, day),
                ..WatchInput::default()
            },
        }
    }

    #[test]
    fn each_watch_knows_which_time_it_was() {
        // The latest first, as the library has them.
        let watched = [watch(3, 1, 20), watch(2, 2, 10), watch(1, 1, 5)];
        let watches = Watches::of(&watched);
        assert_eq!(watches.latest[&1].id, 3);
        assert_eq!(
            (watches.times[&1], watches.times[&3], watches.times[&2]),
            (1, 2, 1)
        );
    }

    #[test]
    fn an_anime_is_found_by_any_of_its_titles() {
        let anime = Anime {
            id: 1,
            data: AnimeInput {
                title: "Frieren: Beyond Journey's End".into(),
                title_romaji: Some("Sousou no Frieren".into()),
                ..AnimeInput::default()
            },
            created_at: DateTime::UNIX_EPOCH,
            updated_at: DateTime::UNIX_EPOCH,
        };
        assert!(is_found(&anime, "sousou"));
        assert!(is_found(&anime, "journey"));
        assert!(is_found(&anime, " "));
        assert!(!is_found(&anime, "naruto"));
    }

    #[test]
    fn every_shelf_starts_with_the_latest_watched() {
        assert!(!sorts_of(None).is_empty());
        for shelf in std::iter::once(None).chain(AnimeShelf::ALL.map(Some)) {
            assert_eq!(sorts_of(shelf)[0].0, Sort::Watched);
        }
    }

    #[test]
    fn the_latest_watched_come_first_and_the_rest_by_name() {
        let anime = |id: i64, title: &str| Anime {
            id,
            data: AnimeInput {
                title: title.into(),
                ..AnimeInput::default()
            },
            created_at: DateTime::UNIX_EPOCH,
            updated_at: DateTime::UNIX_EPOCH,
        };
        let all = [
            anime(1, "Zetman"),
            anime(2, "Bebop"),
            anime(3, "Akira"),
            anime(4, "Monster"),
        ];
        // Monster on the 20th, Bebop on the 5th; Zetman and Akira never.
        let watched = [watch(10, 4, 20), watch(11, 2, 5)];
        let watches = Watches::of(&watched);
        let mut sorted: Vec<&Anime> = all.iter().collect();
        sort_anime(&mut sorted, Sort::Watched, &watches);
        let titles: Vec<&str> = sorted.iter().map(|a| a.data.title.as_str()).collect();
        assert_eq!(titles, ["Monster", "Bebop", "Akira", "Zetman"]);
    }
}
