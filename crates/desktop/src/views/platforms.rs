//! What one connected account has, on a page laid out as the profile of a store: who the user is
//! there and what it adds up to, its lists as tabs and a wall of covers. Nothing here enters the
//! catalogue until the user adds it. The way from one account to another is the menu of the title
//! bar.

use std::{cmp::Reverse, collections::HashSet};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Icon, VirtualListScrollHandle, h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{AccountList, AddPlatformGame, GameStatus, Library, Platform, PlatformGame};

use crate::{
    format,
    logos::Logo,
    menu::{Dropdown, Menu, MenuItem},
    nav::Route,
    state::{AppState, SettingsTab, add_to_catalogue, sync_account, sync_accounts},
    theme::{self, TypeScale as _, color},
    views::{
        finished_form::FinishedForm,
        link::LinkDialog,
        page_head,
        tiles::{self, Group, Head, PAGE_PADDING, Tile},
    },
    widgets::{
        Button, Glassy as _, Shape, account_logo, avatar, empty_state, layout_toggle, panel,
        placeholder, platform_icon, sheen, sort_menu, tab, tab_bar, toggle,
    },
};

/// Shows the `npsso` of whoever is signed in to playstation.com.
pub const NPSSO_PAGE: &str = "https://ca.account.sony.com/api/v1/ssocookie";

// The list of covers has to know the height of what is over it before anything is drawn.
const PICTURE: Pixels = px(72.);
const HEADER_TOP: Pixels = px(20.);
const HEADER: Pixels = px(20. + 72. + 12.);
/// Narrower, the figures give their place to the name.
const ROOMY_WINDOW: Pixels = px(1060.);

/// What "Todos" shows. The other lists are only seen by choosing them.
fn in_overview(list: AccountList) -> bool {
    matches!(
        list,
        AccountList::Library | AccountList::Playing | AccountList::Finished
    )
}

fn shown_of(platform: Platform, library: &Library) -> impl Iterator<Item = &PlatformGame> {
    (library.platform_games.iter()).filter(move |game| game.platform == platform && !game.hidden)
}

/// Games of an account that count as the user's.
pub fn overview(platform: Platform, state: &AppState) -> usize {
    shown_of(platform, &state.library)
        .filter(|game| in_overview(game.list))
        .count()
}

/// Who the user is in an account, and whether it is connected: "marcus · 312 jogos".
pub fn standing(platform: Platform, state: &AppState) -> String {
    let count = overview(platform, state);
    if !state.is_configured(platform) && count == 0 {
        return "Não conectada".to_owned();
    }
    let name = (state.profiles.iter())
        .find(|profile| profile.platform == platform)
        .map(|profile| profile.name.clone());
    let count = format::count(count, "jogo", "jogos");
    match name {
        Some(name) => format!("{name} · {count}"),
        None => count,
    }
}

/// The picture the user has in an account, or its logo: VNDB has no pictures. It fills its frame.
pub fn picture(platform: Platform, cx: &mut App) -> AnyElement {
    let pictured = (AppState::get(cx).profiles.iter())
        .find(|profile| profile.platform == platform && profile.avatar_url.is_some())
        .cloned();
    match pictured {
        Some(profile) => avatar(profile.avatar_url.as_deref(), &profile.name, cx),
        None => account_logo(platform).into_any_element(),
    }
}

/// How a game of an account enters the catalogue at once, from its cover: as the account says the
/// user left it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Join {
    Add(GameStatus),
    /// Finished there: opens the form, for the user to confirm the playthrough.
    Finish,
    /// Finished there and here: only the user knows whether that was the same time.
    Which,
    /// The catalogue has a game of this title, and adding it would make a second one.
    Link,
}

impl Join {
    /// None for a game that has nothing left to be done.
    fn of(game: &PlatformGame, has_same_title: bool, is_finished_here: bool) -> Option<Self> {
        let is_finished = game.list == AccountList::Finished;
        if game.game_id.is_some() {
            return (is_finished && game.finished_id.is_none()).then_some(match is_finished_here {
                true => Self::Which,
                false => Self::Finish,
            });
        }
        Some(match game.list {
            _ if has_same_title => Self::Link,
            AccountList::Finished => Self::Finish,
            AccountList::Wishlist => Self::Add(GameStatus::Wishlist),
            AccountList::Playing => Self::Add(GameStatus::Playing),
            AccountList::Paused => Self::Add(GameStatus::Paused),
            AccountList::Dropped => Self::Add(GameStatus::Dropped),
            AccountList::Library => Self::Add(GameStatus::Backlog),
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Add(GameStatus::Wishlist) => "Guardar no catálogo",
            Self::Add(GameStatus::Playing) => "Pôr em jogando",
            Self::Add(GameStatus::Paused) => "Pôr em pausados",
            Self::Add(GameStatus::Dropped) => "Pôr em largados",
            Self::Add(_) => "Pôr no backlog",
            Self::Finish => "Marcar como zerado",
            Self::Which => "Qual das vezes é essa?",
            Self::Link => "Vincular ao jogo do catálogo",
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Self::Add(_) => IconName::Plus,
            Self::Finish => IconName::Trophy,
            Self::Which | Self::Link => IconName::Link,
        }
    }

    pub fn run(self, platform: Platform, external_id: &str, window: &mut Window, cx: &mut App) {
        let status = match self {
            Self::Add(status) => status,
            Self::Finish | Self::Which | Self::Link => {
                let game = (AppState::get(cx).library.platform_games.iter())
                    .find(|game| game.platform == platform && game.external_id == external_id)
                    .cloned();
                return match game {
                    Some(game) if self == Self::Finish => {
                        FinishedForm::open_from_account(&game, window, cx);
                    }
                    Some(game) => LinkDialog::open(game, window, cx),
                    None => {}
                };
            }
        };
        let request = AddPlatformGame {
            platform,
            external_id: external_id.to_owned(),
            game_id: None,
            status: Some(status),
        };
        add_to_catalogue(request, window, cx);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    Played,
    Hours,
    Trophies,
    Added,
    Rating,
    Title,
}

type Sorts = &'static [(Sort, &'static str, IconName)];

const STEAM: Sorts = &[
    (Sort::Played, "Jogados por último", IconName::Clock),
    (Sort::Hours, "Mais jogados", IconName::Gamepad2),
    (Sort::Title, "Título", IconName::ArrowDownAZ),
];
const PLAYSTATION: Sorts = &[
    (Sort::Played, "Jogados por último", IconName::Clock),
    (Sort::Hours, "Mais jogados", IconName::Gamepad2),
    (Sort::Trophies, "Mais troféus", IconName::Trophy),
    (Sort::Title, "Título", IconName::ArrowDownAZ),
];
const VNDB: Sorts = &[
    (Sort::Added, "Adicionados por último", IconName::Plus),
    (Sort::Rating, "Maior nota", IconName::Star),
    (Sort::Title, "Título", IconName::ArrowDownAZ),
];
const WISHES: Sorts = &[
    (Sort::Added, "Adicionados por último", IconName::Plus),
    (Sort::Title, "Título", IconName::ArrowDownAZ),
];

/// The orders that make sense in a list. It starts with the first.
fn sorts_of(platform: Platform, list: Option<AccountList>) -> Sorts {
    match (platform, list) {
        (_, Some(AccountList::Wishlist)) => WISHES,
        (Platform::Steam, _) => STEAM,
        (Platform::Playstation, _) => PLAYSTATION,
        (Platform::Vndb, _) => VNDB,
    }
}

fn sort_games(games: &mut [&PlatformGame], sort: Sort) {
    // Those that tie, such as the ones never played, by name.
    games.sort_by_cached_key(|game| format::fold(&game.name));
    match sort {
        Sort::Title => {}
        Sort::Played => games.sort_by_key(|game| Reverse(game.last_played_at)),
        Sort::Hours => games.sort_by_key(|game| Reverse(game.playtime_minutes)),
        Sort::Trophies => games.sort_by_key(|game| Reverse(game.trophy_progress)),
        Sort::Added => games.sort_by_key(|game| Reverse(game.added_at)),
        Sort::Rating => games.sort_by_key(|game| Reverse(game.rating)),
    }
}

pub struct PlatformView {
    platform: Platform,
    search: Entity<InputState>,
    /// `None` shows the games the user has played, see [`in_overview`].
    list: Option<AccountList>,
    only_new: bool,
    /// The order chosen, for the lists that have it.
    sort: Option<Sort>,
    scroll: VirtualListScrollHandle,
    _search_changed: Subscription,
}

/// What the page shows.
struct Contents {
    tiles: Vec<Tile>,
    /// The lists with something on them, and how many each has with the filters.
    lists: Vec<(Option<AccountList>, usize)>,
    /// The account has games, though the filters may leave none.
    has_any: bool,
}

impl PlatformView {
    pub fn new(platform: Platform, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Buscar nesta conta"));
        Self {
            platform,
            _search_changed: cx.subscribe(&search, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.back_to_top(cx);
                }
            }),
            search,
            list: None,
            only_new: false,
            sort: None,
            scroll: crate::nav::scroll_of(Route::Platform(platform), cx).into(),
        }
    }

    fn back_to_top(&mut self, cx: &mut Context<Self>) {
        self.scroll.set_offset(Point::default());
        cx.notify();
    }

    /// Takes every filter away.
    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.only_new = false;
        self.back_to_top(cx);
    }

    fn sort(&self) -> Sort {
        let sorts = sorts_of(self.platform, self.list);
        (self.sort)
            .filter(|sort| sorts.iter().any(|(other, ..)| other == sort))
            .unwrap_or(sorts[0].0)
    }

    fn contents(&self, cx: &App) -> Contents {
        let state = AppState::get(cx);
        let query = self.search.read(cx).value();
        let every: Vec<&PlatformGame> = shown_of(self.platform, &state.library).collect();
        let found: Vec<&PlatformGame> = (every.iter().copied())
            .filter(|game| !self.only_new || game.game_id.is_none())
            .filter(|game| {
                std::iter::once(&game.name)
                    .chain(&game.alternative_titles)
                    .any(|name| format::matches(name, &query))
            })
            .collect();
        let holds = |list: Option<AccountList>, game: &PlatformGame| match list {
            Some(list) => game.list == list,
            None => in_overview(game.list),
        };
        let mut lists: Vec<Option<AccountList>> = (AccountList::ALL.into_iter())
            // The list being shown stays, even if a sync has just emptied it.
            .filter(|list| self.list == Some(*list) || every.iter().any(|game| game.list == *list))
            .map(Some)
            .collect();
        // Alone among those of the first tab, a list would only repeat it.
        let is_first = |list: &Option<AccountList>| list.is_some_and(in_overview);
        if lists.iter().filter(|list| is_first(list)).count() == 1 {
            lists.retain(|list| !is_first(list) || *list == self.list);
        }
        lists.insert(0, None);
        let lists = (lists.into_iter())
            .map(|list| (list, found.iter().filter(|game| holds(list, game)).count()))
            .collect();

        let mut games: Vec<&PlatformGame> = (found.into_iter())
            .filter(|game| holds(self.list, game))
            .collect();
        sort_games(&mut games, self.sort());
        let titles: HashSet<String> = (state.library.games.iter())
            .map(|game| format::fold(&game.data.title))
            .collect();
        let tiles = (games.into_iter())
            .map(|game| {
                let has_same_title =
                    game.game_id.is_none() && titles.contains(&format::fold(&game.name));
                let is_finished_here =
                    (game.game_id).is_some_and(|id| state.finished_of(id).next().is_some());
                Tile::of_account(game, Join::of(game, has_same_title, is_finished_here))
            })
            .collect();
        Contents {
            tiles,
            lists,
            has_any: !every.is_empty(),
        }
    }

    /// Who the user is there, what it adds up to and what is done with the account.
    fn header(&self, is_roomy: bool, cx: &mut Context<Self>) -> Div {
        let platform = self.platform;
        let state = AppState::get(cx);
        let is_configured = state.is_configured(platform);
        let is_syncing = state.syncing.contains(&platform);
        let profile = (state.profiles.iter())
            .find(|profile| profile.platform == platform)
            .cloned();
        let name = format::platform(platform);
        let about = match (&profile, is_configured) {
            (Some(_), true) => name.to_owned(),
            (Some(_), false) => format!("{name} · desconectada"),
            (None, true) => "Conectada".to_owned(),
            (None, false) => "Não conectada".to_owned(),
        };
        let figures = figures(platform, &state.library);
        let has_figures = is_roomy && !figures.is_empty();
        let has_picture = (profile.as_ref()).is_some_and(|profile| profile.avatar_url.is_some());
        let picture = div()
            .relative()
            .flex_none()
            .size(PICTURE)
            .child(match platform {
                _ if has_picture => picture(platform, cx),
                Platform::Vndb => Logo::Vndb.tile(PICTURE).into_any_element(),
                _ => h_flex()
                    .size_full()
                    .justify_center()
                    .rounded_full()
                    .bg(sheen())
                    .text_color(color(theme::STRONG))
                    .child(platform_icon(platform).size(px(34.)))
                    .into_any_element(),
            })
            // Over the picture, which says who and not where.
            .when(has_picture, |this| {
                this.child(
                    h_flex()
                        .absolute()
                        .right(px(-2.))
                        .bottom(px(-2.))
                        .size(px(26.))
                        .justify_center()
                        .rounded_full()
                        .border_2()
                        .border_color(color(theme::SIDEBAR))
                        .bg(color(theme::RAISED))
                        .text_color(color(theme::STRONG))
                        .child(platform_icon(platform).size(px(14.))),
                )
            });
        h_flex()
            .h(HEADER)
            .pt(HEADER_TOP)
            .pb_3()
            // One with the band of the tabs under it.
            .mx(-PAGE_PADDING)
            .px(PAGE_PADDING)
            .bg(color(theme::SIDEBAR))
            .gap_5()
            .child(picture)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_step(theme::HEADING)
                            .font_weight(FontWeight::BOLD)
                            .text_color(color(theme::STRONG))
                            .child(profile.map_or_else(|| name.to_owned(), |profile| profile.name)),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_step(theme::BODY)
                            .text_color(color(theme::MUTED))
                            .child(about),
                    ),
            )
            .when(has_figures, |this| {
                this.child(h_flex().flex_none().gap_8().pr_4().children(figures))
            })
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .child(
                        Button::new("sync")
                            .accented()
                            .icon(IconName::RefreshCw)
                            .label("Sincronizar")
                            .loading(is_syncing)
                            .disabled(is_syncing || !is_configured)
                            .on_click(move |_, window, cx| {
                                sync_account(platform, window, cx, |_| {});
                            }),
                    )
                    .child(more(platform)),
            )
    }

    fn head(
        &self,
        lists: &[(Option<AccountList>, usize)],
        is_roomy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tabs = tab_bar(
            lists.iter().position(|(list, _)| *list == self.list),
            lists.iter().enumerate().map(|(index, &(list, count))| {
                let title = match (list, self.platform) {
                    (Some(list), platform) => format::account_list(platform, list),
                    (None, Platform::Vndb) => "Todos",
                    // The wishes are not among them.
                    (None, _) => "Jogos",
                };
                let count = Some(count.to_string());
                tab(("list", index), None, title, count, self.list == list).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.list = list;
                        this.back_to_top(cx);
                    },
                ))
            }),
        );
        let left = h_flex()
            .flex_none()
            .gap_2()
            .child(
                div().w(px(230.)).child(
                    Input::new(&self.search)
                        .prefix(Icon::new(IconName::Search).size_4())
                        .cleanable(true),
                ),
            )
            .child(
                toggle("only-new", "Só fora do catálogo", self.only_new).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.only_new = !this.only_new;
                        this.back_to_top(cx);
                    },
                )),
            );
        let view = cx.entity().downgrade();
        let sorts = sorts_of(self.platform, self.list);
        let right = h_flex()
            .flex_none()
            .gap_2()
            .child(sort_menu(sorts, self.sort(), move |sort, cx| {
                view.update(cx, |view, cx| {
                    view.sort = Some(sort);
                    view.back_to_top(cx);
                })
                .ok();
            }))
            .child(layout_toggle(cx));
        v_flex()
            .child(self.header(is_roomy, cx))
            .child(page_head::layout(
                tabs,
                None,
                page_head::filters(left, right),
            ))
            .into_any_element()
    }

    /// What is said where the covers would be.
    fn nothing(&self, has_any: bool, cx: &mut Context<Self>) -> Div {
        let is_configured = AppState::get(cx).is_configured(self.platform);
        if has_any {
            return empty_state(
                IconName::Search,
                "Nada encontrado",
                "Nenhum jogo daqui combina com esses filtros.",
            )
            .child(
                Button::new("clear-filters")
                    .glassy()
                    .mt_2()
                    .label("Limpar filtros")
                    .on_click(cx.listener(|this, _, window, cx| this.clear(window, cx))),
            );
        }
        if is_configured {
            return empty_state(
                IconName::Gamepad2,
                "Nenhum jogo ainda",
                "Sincronize para ver o que há na sua conta. Só entra no catálogo o que você \
                 adicionar.",
            );
        }
        empty_state(
            IconName::Unplug,
            format!("{} não está conectada", format::platform(self.platform)),
            "O passo a passo e os campos estão em Configurações > Integrações.",
        )
        .child(
            Button::new("open-settings")
                .accented()
                .mt_2()
                .label("Conectar")
                .on_click(|_, _, cx| AppState::open_settings(SettingsTab::Integrations, cx)),
        )
    }
}

/// What is done with an account now and then.
fn more(platform: Platform) -> impl IntoElement {
    Dropdown::new(
        "account-more",
        |is_open| {
            Button::new("account-more")
                .icon(IconName::Ellipsis)
                .when(!is_open, |button| button.tooltip("Mais opções"))
                .glassy_open(is_open)
        },
        move |_, cx| {
            let hidden = (AppState::get(cx).library.platform_games.iter())
                .filter(|game| game.platform == platform && game.hidden)
                .count();
            Menu::new()
                .item(
                    MenuItem::new("Sincronizar todas as contas", IconName::RefreshCw)
                        .on_click(sync_accounts),
                )
                .separator()
                .item(
                    MenuItem::new("Dados de acesso", IconName::Plug)
                        .on_click(|_, cx| AppState::open_settings(SettingsTab::Integrations, cx)),
                )
                .item(
                    MenuItem::new(
                        match hidden {
                            0 => "Jogos ocultos".to_owned(),
                            _ => format!("Jogos ocultos ({hidden})"),
                        },
                        IconName::EyeOff,
                    )
                    .on_click(|_, cx| AppState::open_settings(SettingsTab::Hidden, cx)),
                )
        },
    )
    .anchor(Anchor::TopRight)
}

/// What an account adds up to, beside the name. The tabs count the games of each list already.
fn figures(platform: Platform, library: &Library) -> Vec<Div> {
    let games: Vec<&PlatformGame> = shown_of(platform, library)
        .filter(|game| in_overview(game.list))
        .collect();
    if games.is_empty() {
        return Vec::new();
    }
    let count = |keep: fn(&PlatformGame) -> bool| games.iter().filter(|game| keep(game)).count();
    let hours = games.iter().map(|game| game.playtime_minutes).sum::<i64>() / 60;
    let whole = |number: usize| format::thousands(u32::try_from(number).unwrap_or(u32::MAX));
    let mut figures = Vec::new();
    if hours > 0 {
        let hours = u32::try_from(hours).unwrap_or(u32::MAX);
        figures.push(figure(format::thousands(hours), "horas jogadas"));
    }
    match platform {
        Platform::Playstation => figures.push(figure(
            whole(count(|game| game.trophy_progress == Some(100))),
            "com 100% dos troféus",
        )),
        Platform::Vndb => figures.push(figure(
            whole(count(|game| game.list == AccountList::Finished)),
            "terminadas",
        )),
        Platform::Steam => figures.push(figure(
            whole(count(|game| game.playtime_minutes == 0)),
            "nunca jogados",
        )),
    }
    figures.push(figure(
        format!(
            "{} de {}",
            whole(count(|game| game.game_id.is_some())),
            whole(games.len())
        ),
        "no catálogo",
    ));
    figures
}

fn figure(value: String, label: &'static str) -> Div {
    v_flex()
        .items_end()
        .child(
            div()
                .text_step(theme::SUBHEADING)
                .font_weight(FontWeight::BOLD)
                .text_color(color(theme::STRONG))
                .child(value),
        )
        .child(
            div()
                .text_step(theme::LABEL)
                .text_color(color(theme::MUTED))
                .child(label),
        )
}

/// The page while the catalogue loads: blocks at the sizes of what comes.
pub fn skeleton(platform: Platform, window: &Window) -> Div {
    v_flex()
        .size_full()
        .overflow_hidden()
        .child(
            h_flex()
                .flex_none()
                .h(HEADER)
                .pt(HEADER_TOP)
                .pb_3()
                .bg(color(theme::SIDEBAR))
                .px(PAGE_PADDING)
                .gap_5()
                .child(placeholder().size(PICTURE).rounded_full())
                .child(
                    v_flex()
                        .gap_2()
                        .child(placeholder().w(px(200.)).h(px(26.)))
                        .child(placeholder().w(px(90.)).h(px(12.))),
                ),
        )
        .child(page_head::skeleton(Shape::of(platform), window))
}

impl Render for PlatformView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_expired = self.platform == Platform::Playstation
            && AppState::get(cx).integrations.playstation_expired;
        let is_roomy = window.viewport_size().width >= ROOMY_WINDOW;
        let Contents {
            tiles,
            lists,
            has_any,
        } = self.contents(cx);
        let body = if tiles.is_empty() {
            // Without a game there is no list to choose either.
            let head = match has_any {
                true => self.head(&lists, is_roomy, cx),
                // The line the tabs would draw under the band.
                false => self
                    .header(is_roomy, cx)
                    .border_b_1()
                    .border_color(color(theme::BORDER))
                    .into_any_element(),
            };
            v_flex()
                .size_full()
                .child(div().flex_none().px(PAGE_PADDING).child(head))
                .child(self.nothing(has_any, cx))
        } else {
            let head = Head {
                query: self.search.read(cx).value(),
                height: HEADER + page_head::height(1),
                gap: page_head::END,
                draw: Box::new(move |this: &mut Self, cx| this.head(&lists, is_roomy, cx)),
            };
            let groups = vec![Group::untitled(tiles)];
            tiles::wall(cx.entity(), head, groups, &self.scroll, window, cx)
        };
        v_flex()
            .size_full()
            .when(is_expired, |this| {
                this.child(
                    div()
                        .flex_none()
                        .px(PAGE_PADDING)
                        .pt_5()
                        .child(expired_notice()),
                )
            })
            .child(div().flex_1().min_h_0().child(body))
    }
}

/// What to do once Sony stops accepting the sign-in. Only the user can get a new one.
fn expired_notice() -> impl IntoElement {
    const STEPS: [&str; 3] = [
        "1. Entre na sua conta em playstation.com, no navegador.",
        "2. Abra a página do npsso e copie o valor. Ele vale como uma senha.",
        "3. Em Configurações > Integrações, cole no campo NPSSO da PlayStation e salve.",
    ];
    panel()
        .border_color(color(theme::GOLD).opacity(0.5))
        .child(
            h_flex()
                .items_start()
                .gap_3()
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .size_5()
                        .text_color(color(theme::GOLD)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(theme::STRONG))
                                .child("O acesso à PlayStation venceu"),
                        )
                        .child(div().text_color(color(theme::MUTED)).child(
                            "Seus jogos continuam aqui, mas param de atualizar até você trocar o código.",
                        ))
                        .children(STEPS.map(|step| div().child(step))),
                ),
        )
        .child(
            h_flex()
                .gap_2()
                .child(
                    Button::new("open-playstation").glassy()
                        .label("Abrir playstation.com")
                        .on_click(|_, _, cx| cx.open_url("https://www.playstation.com")),
                )
                .child(
                    Button::new("open-npsso").glassy()
                        .label("Página do npsso")
                        .on_click(|_, _, cx| cx.open_url(NPSSO_PAGE)),
                ),
        )
}

/// What the account knows about a game, in words.
pub fn account_details(game: &PlatformGame) -> Vec<String> {
    let mut details = Vec::new();
    // Steam and PlayStation only tell a wishlist from the rest, and the rest has play time.
    if game.platform == Platform::Vndb || game.list == AccountList::Wishlist {
        details.push(match game.list {
            AccountList::Library => "Na sua lista".to_owned(),
            AccountList::Playing => "Lendo".to_owned(),
            AccountList::Finished => "Terminado".to_owned(),
            AccountList::Paused => "Pausado".to_owned(),
            AccountList::Dropped => "Largado".to_owned(),
            AccountList::Wishlist => match game.added_at {
                Some(date) => format!(
                    "Na lista de desejos desde {}",
                    format::date(date.date_naive())
                ),
                None => "Na lista de desejos".to_owned(),
            },
        });
    } else {
        if game.shared {
            details.push("Família Steam".to_owned());
        }
        details.push(format::playtime(game.playtime_minutes));
    }
    details.extend(
        game.trophy_progress
            .map(|progress| format!("{progress}% dos troféus")),
    );
    details.extend(
        game.last_played_at
            .map(|date| format!("Última vez em {}", format::date(date.date_naive()))),
    );
    details.extend(match (game.started_on, game.finished_on) {
        (Some(start), Some(finish)) => Some(format!(
            "{} a {}",
            format::date(start),
            format::date(finish)
        )),
        (Some(start), None) => Some(format!("Desde {}", format::date(start))),
        (None, Some(finish)) => Some(format!("Em {}", format::date(finish))),
        (None, None) => None,
    });
    details.extend(game.rating.map(|rating| format!("Nota {rating}")));
    details
}

#[cfg(test)]
mod tests {
    use chrono::{TimeDelta, Utc};
    use uroboros_shared::{AccountList, GameStatus, Platform, PlatformGame};

    use super::{Join, Sort, sort_games};

    fn game(name: &str, list: AccountList) -> PlatformGame {
        PlatformGame {
            list,
            ..PlatformGame::new(Platform::Steam, name.into(), name.into())
        }
    }

    #[test]
    fn a_game_joins_as_the_account_says_it_was_left() {
        let owned = game("Owned", AccountList::Library);
        assert_eq!(
            Join::of(&owned, false, false),
            Some(Join::Add(GameStatus::Backlog))
        );
        // A second copy of a game of the catalogue is never offered.
        assert_eq!(Join::of(&owned, true, false), Some(Join::Link));
        let linked = PlatformGame {
            game_id: Some(1),
            ..owned
        };
        assert_eq!(Join::of(&linked, false, false), None);
    }

    #[test]
    fn a_game_finished_there_is_only_recorded_by_the_user() {
        let finished = game("Finished", AccountList::Finished);
        assert_eq!(Join::of(&finished, false, false), Some(Join::Finish));
        let linked = PlatformGame {
            game_id: Some(1),
            ..finished
        };
        assert_eq!(Join::of(&linked, false, false), Some(Join::Finish));
        assert_eq!(Join::of(&linked, false, true), Some(Join::Which));
        let told = PlatformGame {
            finished_id: Some(2),
            ..linked
        };
        assert_eq!(Join::of(&told, false, true), None);
    }

    #[test]
    fn those_never_played_come_last_and_by_name() {
        let now = Utc::now();
        let played = |name: &str, days: i64| PlatformGame {
            last_played_at: Some(now - TimeDelta::days(days)),
            ..game(name, AccountList::Library)
        };
        let games = [
            game("Zelda", AccountList::Library),
            played("Older", 9),
            game("Abzu", AccountList::Library),
            played("Newer", 1),
        ];
        let mut sorted: Vec<&PlatformGame> = games.iter().collect();
        sort_games(&mut sorted, Sort::Played);
        let names: Vec<&str> = sorted.iter().map(|game| game.name.as_str()).collect();
        assert_eq!(names, ["Newer", "Older", "Abzu", "Zelda"]);
    }
}
