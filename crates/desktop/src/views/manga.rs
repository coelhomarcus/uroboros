//! The manga: the whole catalogue of them on one page, as a wall of covers, laid out as the diary of
//! the games. Its tabs are the shelves. Every manga is added by hand; AniList only describes them.

use std::collections::HashMap;

use chrono::{Datelike as _, Local};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Icon, VirtualListScrollHandle, WindowExt as _, h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{Manga, MangaInput, MangaStatus, MediaKind, ReadEntry};

use crate::{
    edit::Edit,
    format,
    menu::{Menu, MenuItem},
    nav::{MangaShelf, Route},
    state::{AppState, Phase, change, save_media, submit},
    toast,
    views::{
        add_manga::AddManga,
        game_form::text_input,
        media_count, page_head,
        tiles::{self, Group, Head, PAGE_PADDING, Tile},
        watch_form::WatchForm,
    },
    widgets::{
        Button, Glassy as _, confirm_removal, empty_state, layout_toggle, sort_menu, tab, tab_bar,
    },
};

/// The shelf of a manga as its cover shows it.
pub fn shelf(status: MangaStatus) -> tiles::Shelf {
    tiles::Shelf {
        icon: status_icon(status),
        tint: crate::theme::manga_status_color(status),
        label: format::manga_status(status),
        is_current: status == MangaStatus::Reading,
    }
}

pub fn status_icon(status: MangaStatus) -> IconName {
    match status {
        MangaStatus::Reading => IconName::BookOpen,
        MangaStatus::Planning => IconName::Bookmark,
        MangaStatus::Paused => IconName::Pause,
        MangaStatus::Dropped => IconName::Ban,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    Added,
    /// The latest changed first: the chapter counted last, on the shelf of those being read.
    Updated,
    Title,
    /// When it first came out, the latest first.
    Aired,
    /// The latest read to its end first, under their years on the shelf of those read; those never
    /// finished, or with no date, after them by name. The order every shelf starts in.
    Read,
    Rating,
}

type Sorts = &'static [(Sort, &'static str, IconName)];

const EVERY: Sorts = &[
    (Sort::Read, "Lidos por último", IconName::CircleCheck),
    (Sort::Added, "Adicionados por último", IconName::Plus),
    (Sort::Rating, "Maior nota", IconName::Star),
    (Sort::Title, "Título", IconName::ArrowDownAZ),
    (Sort::Aired, "Publicação", IconName::CalendarDays),
];
const READING: Sorts = &[
    (Sort::Read, "Lidos por último", IconName::CircleCheck),
    (Sort::Updated, "Atualizados por último", IconName::BookOpen),
    (Sort::Added, "Adicionados por último", IconName::Plus),
    (Sort::Title, "Título", IconName::ArrowDownAZ),
];
const READ: Sorts = &[
    (Sort::Read, "Lidos por último", IconName::CircleCheck),
    (Sort::Rating, "Maior nota", IconName::Star),
    (Sort::Title, "Título", IconName::ArrowDownAZ),
];
const OTHERS: Sorts = &[
    (Sort::Read, "Lidos por último", IconName::CircleCheck),
    (Sort::Added, "Adicionados por último", IconName::Plus),
    (Sort::Title, "Título", IconName::ArrowDownAZ),
    (Sort::Aired, "Publicação", IconName::CalendarDays),
];

fn sorts_of(shelf: Option<MangaShelf>) -> Sorts {
    match shelf {
        None => EVERY,
        Some(MangaShelf::Reading) => READING,
        Some(MangaShelf::Read) => READ,
        Some(_) => OTHERS,
    }
}

pub struct MangaView {
    search: Entity<InputState>,
    /// The order chosen for each shelf.
    sorts: Vec<(Option<MangaShelf>, Sort)>,
    scroll: VirtualListScrollHandle,
    /// The shelf on screen, to start each one at its top.
    shown: Option<MangaShelf>,
    _search_changed: Subscription,
}

impl MangaView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = text_input("", "Buscar nos mangás", window, cx);
        Self {
            _search_changed: cx.subscribe(&search, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.scroll.set_offset(Point::default());
                    cx.notify();
                }
            }),
            search,
            sorts: Vec::new(),
            scroll: crate::nav::scroll_of(Route::Manga, cx).into(),
            shown: None,
        }
    }

    fn sort_of(&self, shelf: Option<MangaShelf>) -> Sort {
        let sorts = sorts_of(shelf);
        (self.sorts.iter())
            .find(|(other, _)| *other == shelf)
            .map(|(_, sort)| *sort)
            .filter(|sort| sorts.iter().any(|(other, _, _)| other == sort))
            .unwrap_or(sorts[0].0)
    }

    fn set_sort(&mut self, shelf: Option<MangaShelf>, sort: Sort, cx: &mut Context<Self>) {
        self.sorts.retain(|(other, _)| *other != shelf);
        self.sorts.push((shelf, sort));
        cx.notify();
    }

    /// What is on screen, and how many each shelf has with the search, "Todos" first.
    fn shelve(
        &self,
        shelf: Option<MangaShelf>,
        cx: &App,
    ) -> (Vec<Group>, Vec<(Option<MangaShelf>, usize)>) {
        let state = AppState::get(cx);
        let query = self.search.read(cx).value();
        let found: Vec<&Manga> = (state.library.manga.iter())
            .filter(|manga| is_found(manga, &query))
            .collect();
        let reads = Reads::of(&state.library.read);
        let holds = |shelf: MangaShelf, manga: &Manga| {
            shelf.holds(manga, reads.latest.contains_key(&manga.id))
        };
        let by_id: HashMap<i64, &Manga> = found.iter().map(|manga| (manga.id, *manga)).collect();
        let read: Vec<(&ReadEntry, &Manga)> = (state.library.read.iter())
            .filter_map(|entry| Some((entry, *by_id.get(&entry.data.manga_id)?)))
            .collect();

        let mut counts = vec![(None, found.len())];
        counts.extend(MangaShelf::ALL.map(|shelf| {
            let count = match shelf {
                // Each time counts here, as it has a cover of its own.
                MangaShelf::Read => read.len(),
                _ => found.iter().filter(|manga| holds(shelf, manga)).count(),
            };
            (Some(shelf), count)
        }));

        let sort = self.sort_of(shelf);
        let groups = if shelf == Some(MangaShelf::Read) {
            read_groups(read, sort, &reads)
        } else {
            let mut shown: Vec<&Manga> = match shelf {
                None => found,
                Some(shelf) => found.into_iter().filter(|a| holds(shelf, a)).collect(),
            };
            sort_manga(&mut shown, sort, &reads);
            let tiles = (shown.into_iter())
                .map(|manga| {
                    let latest = reads.latest.get(&manga.id).copied();
                    Tile::manga(manga, latest, shelf.is_none())
                })
                .collect();
            vec![Group::untitled(tiles)]
        };
        let groups = (groups.into_iter())
            .filter(|group| !group.tiles.is_empty())
            .collect();
        (groups, counts)
    }

    /// The shelves of the manga and what orders them.
    fn head(
        &self,
        shelf: Option<MangaShelf>,
        counts: &[(Option<MangaShelf>, usize)],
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

    fn nothing(&self, shelf: Option<MangaShelf>, cx: &mut Context<Self>) -> Div {
        let state = AppState::get(cx);
        if state.library.manga.is_empty() {
            return empty_state(
                IconName::Tv,
                "Nenhum mangá ainda",
                "Procure um no AniList, light novels também, e diga onde ele está para você.",
            )
            .child(
                Button::new("add-first-manga")
                    .accented()
                    .mt_2()
                    .icon(IconName::Plus)
                    .label("Adicionar mangá")
                    .on_click(|_, window, cx| AddManga::open(None, window, cx)),
            );
        }
        if !self.search.read(cx).value().trim().is_empty() {
            return empty_state(
                IconName::Search,
                "Nada encontrado",
                "Nenhum mangá daqui tem esse nome.",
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
            Some(MangaShelf::Read) => (
                "Nenhum mangá lido",
                "Um mangá entra aqui quando você registra que o leu até o fim, na página dele.",
            ),
            Some(shelf) => (
                shelf.title(),
                "Nenhum mangá está aqui agora. A situação de um mangá muda na página dele.",
            ),
            None => ("Nada aqui", ""),
        };
        empty_state(IconName::Tv, title, text)
    }
}

/// Whether a manga goes by a name like the one searched for, in any of its titles.
fn is_found(manga: &Manga, query: &str) -> bool {
    let data = &manga.data;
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

/// The reads of the catalogue: the latest of each manga, and which time each one was.
struct Reads<'a> {
    latest: HashMap<i64, &'a ReadEntry>,
    /// 2 for the second time a manga was read, and so on, by the id of the read.
    times: HashMap<i64, usize>,
}

impl<'a> Reads<'a> {
    /// `read` comes the latest first.
    fn of(read: &'a [ReadEntry]) -> Self {
        let mut latest = HashMap::new();
        for entry in read {
            latest.entry(entry.data.manga_id).or_insert(entry);
        }
        let mut seen: HashMap<i64, usize> = HashMap::new();
        let times = (read.iter().rev())
            .map(|entry| {
                let time = seen.entry(entry.data.manga_id).or_default();
                *time += 1;
                (entry.id, *time)
            })
            .collect();
        Self { latest, times }
    }

    fn rating(&self, manga: &Manga) -> Option<u8> {
        self.latest
            .get(&manga.id)
            .and_then(|entry| entry.data.rating)
    }
}

fn sort_manga(manga: &mut [&Manga], sort: Sort, reads: &Reads) {
    match sort {
        Sort::Added => manga.sort_by_key(|a| std::cmp::Reverse(a.created_at)),
        Sort::Updated => manga.sort_by_key(|a| std::cmp::Reverse(a.updated_at)),
        Sort::Title => manga.sort_by_cached_key(|a| format::fold(&a.data.title)),
        Sort::Aired => manga.sort_by_key(|a| std::cmp::Reverse(a.data.published_on)),
        Sort::Rating => manga.sort_by_key(|a| std::cmp::Reverse(reads.rating(a))),
        Sort::Read => manga.sort_by_cached_key(|a| {
            let on = reads.latest.get(&a.id).and_then(|e| e.data.finished_on);
            (
                on.is_none(),
                std::cmp::Reverse(on),
                format::fold(&a.data.title),
            )
        }),
    }
}

/// Every read, under its year while they are in order of time.
fn read_groups(mut read: Vec<(&ReadEntry, &Manga)>, sort: Sort, reads: &Reads) -> Vec<Group> {
    match sort {
        Sort::Rating => read.sort_by_key(|(entry, _)| std::cmp::Reverse(entry.data.rating)),
        Sort::Title => read.sort_by_cached_key(|(_, manga)| format::fold(&manga.data.title)),
        // The latest first, as they come; those with no date, by name.
        Sort::Read => read.sort_by_cached_key(|(entry, manga)| {
            let on = entry.data.finished_on;
            let name = match on {
                Some(_) => String::new(),
                None => format::fold(&manga.data.title),
            };
            (on.is_none(), std::cmp::Reverse(on), name)
        }),
        _ => {}
    }
    let tile = |(entry, manga): (&ReadEntry, &Manga)| {
        let time = reads.times.get(&entry.id).copied().unwrap_or(1);
        Tile::read(entry, manga, time)
    };
    if sort != Sort::Read {
        return vec![Group::untitled(read.into_iter().map(tile).collect())];
    }
    let mut years: Vec<(Option<i32>, Vec<Tile>)> = Vec::new();
    for pair in read {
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

/// What the manga lead with, at the right of their tabs: adding one.
fn action(cx: &App) -> AnyElement {
    let is_ready = AppState::get(cx).phase == Phase::Ready;
    Button::new("add-manga")
        .accented()
        .icon(IconName::Plus)
        .label("Adicionar mangá")
        .disabled(!is_ready)
        .on_click(|_, window, cx| {
            let shelf = match AppState::get(cx).route {
                Route::MangaShelf(shelf) => Some(shelf),
                _ => None,
            };
            AddManga::open(shelf, window, cx);
        })
        .into_any_element()
}

/// A tab for each shelf. Those few use are only there with something on them.
fn shelves(current: Option<MangaShelf>, counts: &[(Option<MangaShelf>, usize)], _: &App) -> Div {
    let mut active = None;
    let mut index = 0;
    let tabs: Vec<_> = (counts.iter())
        .filter_map(|&(shelf, count)| {
            let is_current = shelf == current;
            let is_rare = matches!(
                shelf,
                Some(MangaShelf::Paused | MangaShelf::Dropped | MangaShelf::NoStatus)
            );
            if !is_current && is_rare && count == 0 {
                return None;
            }
            if is_current {
                active = Some(index);
            }
            index += 1;
            let title = shelf.map_or("Todos", MangaShelf::title);
            let target = shelf.map_or(Route::Manga, Route::MangaShelf);
            Some(
                tab(title, None, title, Some(count.to_string()), is_current)
                    .on_click(move |_, _, cx| AppState::navigate(target, cx)),
            )
        })
        .collect();
    tab_bar(active, tabs)
}

impl Render for MangaView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shelf = match AppState::get(cx).route {
            Route::MangaShelf(shelf) => Some(shelf),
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

/// Changes a manga as the user asked and says so.
pub fn save(id: i64, input: MangaInput, message: &'static str, window: &mut Window, cx: &mut App) {
    save_media(
        MediaKind::Manga,
        id,
        window,
        cx,
        move |api| async move { api.update_manga(id, input).await },
        move |result, window, cx| {
            if let Ok(saved) = result {
                toast::success(message, window, cx);
                let edit = Edit::from(saved);
                AppState::global(cx).update(cx, |state, cx| state.apply(vec![edit], cx));
            }
        },
    );
}

/// Puts a manga on another shelf.
pub fn set_status(manga: &Manga, status: Option<MangaStatus>, window: &mut Window, cx: &mut App) {
    // What it is now: the menu was built before the last change came in.
    let Some(manga) = AppState::get(cx).manga(manga.id).cloned() else {
        return;
    };
    let mut input = manga.data.clone();
    // One already begun was not begun today.
    if status == Some(MangaStatus::Reading) && input.status != status && input.progress == 0 {
        input.started_on = input.started_on.or(Some(Local::now().date_naive()));
    }
    input.status = status;
    save(manga.id, input, "Situação atualizada", window, cx);
}

/// Takes a manga out of the catalogue with what was recorded of it, once the user says so.
pub fn remove(manga: &Manga, window: &mut Window, cx: &mut App) {
    let (id, title) = (manga.id, manga.data.title.clone());
    let reads = AppState::get(cx).reads_of(id).count();
    let lost = match reads {
        0 => String::new(),
        n => format!(
            " e {}",
            format::count(n, "registro de leitura", "registros de leitura")
        ),
    };
    confirm_removal(
        format!("Remover {title}?"),
        format!("O mangá sai do catálogo{lost}. Não dá para desfazer."),
        window,
        cx,
        move |window, cx| {
            submit(
                window,
                cx,
                move |api| async move { api.delete_manga(id).await },
                move |result, window, cx| {
                    if result.is_ok() {
                        AppState::leave_manga(id, cx);
                        toast::success("Mangá removido", window, cx);
                        AppState::global(cx).update(cx, |state, cx| {
                            state.apply(vec![Edit::MangaRemoved(id)], cx)
                        });
                    }
                },
            );
        },
    );
}

/// What a right click on the cover of a manga offers.
pub fn tile_menu(id: i64, read: Option<i64>, cx: &App) -> Menu {
    let state = AppState::get(cx);
    let Some(manga) = state.manga(id).cloned() else {
        return Menu::new();
    };
    let entry = read.and_then(|read| state.library.read.iter().find(|e| e.id == read));
    let mut menu =
        Menu::new()
            .min_w(px(220.))
            .submenu(IconName::Layers, "Situação", status_menu(&manga));
    menu = media_count::menu_items(menu, MediaKind::Manga, id, cx);
    if let Some(entry) = entry.cloned() {
        menu = menu.submenu(IconName::Star, "Nota", rating_menu(entry));
    }
    let (recorded, removed) = (manga.clone(), manga);
    menu.separator()
        .item(
            MenuItem::new("Registrar lido", IconName::CircleCheck)
                .on_click(move |window, cx| WatchForm::open_new_read(&recorded, window, cx)),
        )
        .item(
            MenuItem::new("Remover do catálogo", IconName::Trash)
                .on_click(move |window, cx| remove(&removed, window, cx)),
        )
}

/// The shelves a manga can go to, with the one it is on checked.
pub fn status_menu(manga: &Manga) -> Menu {
    let item = |status: Option<MangaStatus>| {
        let manga = manga.clone();
        let label = status.map_or("Sem situação", format::manga_status);
        let icon = status.map_or(IconName::CircleDashed, status_icon);
        MenuItem::new(label, icon)
            .checked(manga.data.status == status)
            .on_click(move |window, cx| set_status(&manga, status, window, cx))
    };
    (MangaStatus::ALL.into_iter())
        .fold(Menu::new(), |menu, status| menu.item(item(Some(status))))
        .separator()
        .item(item(None))
}

/// The ratings a read can have. It changes that read because the user asked.
fn rating_menu(entry: ReadEntry) -> Menu {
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
                    api.update_read(id, input).await
                });
            })
    };
    (1..=10)
        .rev()
        .fold(Menu::new(), |menu, rating| menu.item(item(Some(rating))))
        .separator()
        .item(item(None))
}

/// Closes the dialog the manga was found in, if any, and opens its page.
pub fn open_known(id: i64, window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        window.close_dialog(cx);
    }
    AppState::navigate(Route::MangaPage(id), cx);
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, NaiveDate};
    use uroboros_shared::{Manga, MangaInput, ReadEntry, ReadInput};

    use super::{Reads, is_found, sorts_of};
    use crate::nav::MangaShelf;

    fn read(id: i64, manga_id: i64, day: u32) -> ReadEntry {
        ReadEntry {
            id,
            data: ReadInput {
                manga_id,
                finished_on: NaiveDate::from_ymd_opt(2026, 1, day),
                ..ReadInput::default()
            },
        }
    }

    #[test]
    fn each_read_knows_which_time_it_was() {
        // The latest first, as the library has them.
        let read = [read(3, 1, 20), read(2, 2, 10), read(1, 1, 5)];
        let reads = Reads::of(&read);
        assert_eq!(reads.latest[&1].id, 3);
        assert_eq!(
            (reads.times[&1], reads.times[&3], reads.times[&2]),
            (1, 2, 1)
        );
    }

    #[test]
    fn an_manga_is_found_by_any_of_its_titles() {
        let manga = Manga {
            id: 1,
            data: MangaInput {
                title: "Berserk of Gluttony".into(),
                title_romaji: Some("Boushoku no Berserk".into()),
                ..MangaInput::default()
            },
            created_at: DateTime::UNIX_EPOCH,
            updated_at: DateTime::UNIX_EPOCH,
        };
        assert!(is_found(&manga, "boushoku"));
        assert!(is_found(&manga, "gluttony"));
        assert!(is_found(&manga, " "));
        assert!(!is_found(&manga, "naruto"));
    }

    #[test]
    fn every_shelf_has_an_order_to_start_with() {
        assert!(!sorts_of(None).is_empty());
        for shelf in MangaShelf::ALL {
            assert!(!sorts_of(Some(shelf)).is_empty());
        }
    }
}
