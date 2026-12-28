//! Window frame: the bar at the top and the page, beside the tabs of the settings on theirs.

use crate::widgets::Button;
use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Icon, Sizable as _, TITLE_BAR_HEIGHT as WINDOW_BUTTON, TitleBar,
    WindowExt as _, button::ButtonVariants as _, h_flex, v_flex, window_corner_radii,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{Anime, Comic, GameStatus, Manga, Platform};

use crate::{
    format,
    hint::Hint as _,
    images,
    menu::{Dropdown, Menu, MenuItem},
    nav::{Route, Section, Shelf, Tab},
    place::{self, Place},
    profile,
    state::{AppState, Phase, SettingsTab, notify_error},
    theme::{self, TypeScale as _, color},
    toast,
    views::{
        add_game::AddGame,
        add_media::AddMedia,
        diary::DiaryView,
        friends, game_box, game_page, media_page,
        media_wall::{MediaWall, shelf_in_sight},
        page_head,
        platforms::{self, PlatformView},
        settings::SettingsView,
        sidebar, tiles,
        wishlist::WishlistView,
    },
    widgets::{
        Glassy as _, REFRESH_TURN, Shape, bar_button, empty_state, icon_only, platform_icon,
        pressed, profile_picture, sheen,
    },
};

pub const TITLE_BAR_HEIGHT: Pixels = px(40.);
/// Narrower, the name of the app gives its place to the tabs.
const ROOMY_WINDOW: Pixels = px(1180.);
/// Before the logo. On a Mac, where the app only runs to be worked on, the buttons of the window
/// are there.
const BRAND_INSET: Pixels = if cfg!(target_os = "macos") {
    px(84.)
} else {
    px(16.)
};
/// How long the window is out of sight, minimised or behind another, before its images leave the
/// memory. One that comes back at once keeps them.
const UNSEEN_FOR: Duration = Duration::from_secs(10);

/// Width of the page of a game, an anime, a manga or a comic, which lays itself out from it: the whole window.
pub fn page_width(window: &Window) -> Pixels {
    window.viewport_size().width
}

/// Drawn at [`LOGO_SIZE`], one pixel of the logo for each of the screen.
static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    let svg = include_bytes!("../assets/logo_24.svg").to_vec();
    Arc::new(Image::from_bytes(ImageFormat::Svg, svg))
});

const LOGO_SIZE: Pixels = px(24.);

pub struct Shell {
    /// Takes the focus on a click outside any field, so the field lets go of it.
    focus_handle: FocusHandle,
    diary: Entity<DiaryView>,
    wishlist: Entity<WishlistView>,
    anime: Entity<MediaWall<Anime>>,
    manga: Entity<MediaWall<Manga>>,
    comics: Entity<MediaWall<Comic>>,
    steam: Entity<PlatformView>,
    playstation: Entity<PlatformView>,
    vndb: Entity<PlatformView>,
    settings: Entity<SettingsView>,
    /// The user asked to reload the catalogue and the answer has not arrived.
    reloading: bool,
    /// The wait before the images go, while nobody sees the window. Dropping it keeps them.
    unseen: Option<Task<()>>,
    _visibility_changed: Subscription,
    _state_changed: Subscription,
    _shortcuts: Subscription,
    /// Where the window is, kept as it moves and written when the app closes.
    _place: [Subscription; 2],
}

fn navigation_blocked(window: &mut Window, cx: &mut App) -> bool {
    window.has_active_dialog(cx) || game_box::is_open(window, cx)
}

impl Shell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let main = window.window_handle().window_id();
        let shortcuts = cx.observe_keystrokes(move |this, event, window, cx| {
            if window.window_handle().window_id() != main || navigation_blocked(window, cx) {
                return;
            }
            let key = &event.keystroke;
            match key.key.as_str() {
                // A menu handles its own Escape. Dialog actions are also
                // observed here after closing, so only take an unbound key.
                "escape"
                    if event.action.is_none()
                        && key.modifiers == Modifiers::default()
                        && AppState::get(cx).route.is_page_of_one() =>
                {
                    AppState::back(cx);
                }
                "f5" => this.reload(window, cx),
                "left" if key.modifiers.alt => AppState::back(cx),
                "right" if key.modifiers.alt => AppState::forward(cx),
                _ => {}
            }
        });
        let shell = cx.entity().downgrade();
        let visibility_changed = window.observe_window_visibility(move |visibility, _, cx| {
            let unseen = !visibility.is_visible();
            shell
                .update(cx, |this, cx| {
                    this.unseen = unseen.then(|| Self::release_images(cx));
                })
                .ok();
        });
        Self {
            focus_handle: cx.focus_handle(),
            diary: cx.new(|cx| DiaryView::new(window, cx)),
            wishlist: cx.new(|cx| WishlistView::new(window, cx)),
            anime: cx.new(|cx| MediaWall::new(window, cx)),
            manga: cx.new(|cx| MediaWall::new(window, cx)),
            comics: cx.new(|cx| MediaWall::new(window, cx)),
            steam: cx.new(|cx| PlatformView::new(Platform::Steam, window, cx)),
            playstation: cx.new(|cx| PlatformView::new(Platform::Playstation, window, cx)),
            vndb: cx.new(|cx| PlatformView::new(Platform::Vndb, window, cx)),
            settings: cx.new(|cx| SettingsView::new(window, cx)),
            _state_changed: cx.observe_in(&AppState::global(cx), window, |_, _, _, cx| {
                // Every screen reads the state while rendering, so redraw them all.
                cx.refresh_windows();
            }),
            reloading: false,
            unseen: None,
            _visibility_changed: visibility_changed,
            _shortcuts: shortcuts,
            _place: [
                cx.observe_window_bounds(window, |_, window, cx| {
                    if let Some(place) = Place::of(window, cx) {
                        AppState::global(cx)
                            .update(cx, |state, _| state.config.main_window = Some(place));
                    }
                }),
                cx.on_app_quit(|_, cx| {
                    place::save(cx);
                    async {}
                }),
            ],
        }
    }

    /// A window nobody looks at has no use for the covers in memory, and whatever is in front does.
    fn release_images(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |_, cx| {
            cx.background_executor().timer(UNSEEN_FOR).await;
            cx.update(images::release_all);
        })
    }

    fn title_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let state = AppState::get(cx);
        let route = state.route;
        let (can_go_back, can_go_forward) =
            (state.history.can_go_back(), state.history.can_go_forward());
        let is_roomy = window.viewport_size().width >= ROOMY_WINDOW;
        // Without `occlude`, Windows takes the clicks as window dragging.
        let brand = h_flex()
            .id("brand")
            .occlude()
            .flex_none()
            .pl(BRAND_INSET)
            .pr_2()
            .gap_2p5()
            .cursor_pointer()
            .on_click(|_, _, cx| AppState::navigate(Route::Catalogue, cx))
            .child(img(LOGO.clone()).size(LOGO_SIZE))
            .when(is_roomy && !state.config.hide_app_name, |this| {
                this.child(
                    div()
                        .text_step(theme::SECTION)
                        .font_weight(FontWeight::BOLD)
                        .text_color(color(theme::STRONG))
                        .child("Uroboros"),
                )
            });
        let arrows = h_flex()
            .occlude()
            .flex_none()
            .mr_2()
            .gap_1()
            .child(
                icon_only(
                    Button::new("go-back").ghost(),
                    IconName::ArrowLeft,
                    NAV_BUTTON,
                )
                .tooltip(if route.is_page_of_one() {
                    "Voltar (Esc ou Alt ←)"
                } else {
                    "Voltar (Alt ←)"
                })
                .disabled(!can_go_back)
                .on_click(|_, _, cx| AppState::back(cx)),
            )
            .child(
                icon_only(
                    Button::new("go-forward").ghost(),
                    IconName::ArrowRight,
                    NAV_BUTTON,
                )
                .tooltip("Avançar (Alt →)")
                .disabled(!can_go_forward)
                .on_click(|_, _, cx| AppState::forward(cx)),
            );
        let add = (state.phase == Phase::Ready).then(|| {
            let wishes = route.section() == Some(Section::Wishes);
            let tab = route.tab();
            bar_button("add-game", IconName::Plus, false)
                .tooltip(match tab {
                    Some(Tab::Anime) => "Adicionar anime",
                    Some(Tab::Manga) => "Adicionar mangá",
                    Some(Tab::Comics) => "Adicionar quadrinho",
                    _ if wishes => "Adicionar à Lista de desejos",
                    _ if route == Route::Shelf(Shelf::Finished) => "Registrar jogo zerado",
                    _ => "Adicionar à Biblioteca",
                })
                .on_click(move |_, window, cx| match tab {
                    Some(Tab::Anime) => AddMedia::<Anime>::open(shelf_in_sight(cx), window, cx),
                    Some(Tab::Manga) => AddMedia::<Manga>::open(shelf_in_sight(cx), window, cx),
                    Some(Tab::Comics) => AddMedia::<Comic>::open(shelf_in_sight(cx), window, cx),
                    _ => add_game(wishes, window, cx),
                })
        });
        TitleBar::new()
            .window_controls(false)
            .h(TITLE_BAR_HEIGHT)
            .pl_0()
            .bg(color(theme::SIDEBAR))
            .border_color(color(theme::BORDER))
            .child(brand)
            .child(arrows)
            .child(
                h_flex()
                    .occlude()
                    .flex_none()
                    .h_full()
                    .children(Tab::NAMED.map(|tab| tab_button(tab, route)))
                    .map(|row| {
                        crate::widgets::controls::indicator(
                            row,
                            "sections",
                            Tab::NAMED.iter().position(|t| Some(*t) == route.tab()),
                            true,
                        )
                    }),
            )
            // Empty: what drags the window.
            .child(div().flex_1())
            .child(
                h_flex()
                    .occlude()
                    .flex_none()
                    .pr_2()
                    .gap_1()
                    .children(crate::views::activity::button(cx))
                    .children(add)
                    .child(crate::views::notices::button(cx))
                    .children(friends::open_button(cx))
                    .child(self.me(cx)),
            )
            .children(window_buttons(window, cx))
    }

    /// The picture of the user, over what is theirs and opened now and then: the accounts, the profile
    /// and the settings.
    fn me(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let state = AppState::get(cx);
        let route = state.route;
        let shown = profile::shown(&profile::current(&state.config), &state.profiles);
        let picture = profile_picture(&shown, cx);
        let is_here = route == Route::Settings || route.tab() == Some(Tab::Accounts);
        let shell = cx.entity().downgrade();
        Dropdown::new(
            "me",
            move |is_open| {
                let is_lit = is_open || is_here;
                h_flex()
                    .id("me")
                    .h(px(28.))
                    .pl_1()
                    .pr_1p5()
                    .gap_1()
                    .rounded(theme::RADIUS_SM)
                    .cursor_pointer()
                    .text_color(color(if is_lit { theme::STRONG } else { theme::MUTED }))
                    .when(is_lit, |this| this.bg(sheen()))
                    .hover(|this| this.bg(sheen()).text_color(color(theme::STRONG)))
                    .when(!is_open, |this| this.hint("Contas e configurações"))
                    .child(div().size(px(22.)).flex_none().child(picture))
                    .child(Icon::new(IconName::ChevronDown).size(px(14.)))
            },
            move |_, cx| {
                let route = AppState::get(cx).route;
                let accounts = [Platform::Steam, Platform::Playstation, Platform::Vndb];
                let menu = Menu::new().tall().min_w(px(270.)).header("Contas");
                let menu = accounts.into_iter().fold(menu, |menu, platform| {
                    let page = Route::Platform(platform);
                    let is_expired = platform == Platform::Playstation
                        && AppState::get(cx).integrations.playstation_expired;
                    let standing = match is_expired {
                        true => "O acesso venceu".to_owned(),
                        false => platforms::standing(platform, AppState::get(cx)),
                    };
                    menu.item(
                        MenuItem::new(format::platform(platform), platform_icon(platform))
                            .detail(standing)
                            .unread(is_expired)
                            .picture(move |cx| {
                                div()
                                    .flex_none()
                                    .size(px(32.))
                                    .child(platforms::picture(platform, cx))
                                    .into_any_element()
                            })
                            .checked(route == page)
                            .on_click(move |_, cx| AppState::navigate(page, cx)),
                    )
                });
                let shell = shell.clone();
                menu.separator()
                    .item(
                        MenuItem::new("Editar perfil", IconName::UserPen)
                            .on_click(|_, cx| AppState::open_settings(SettingsTab::Profile, cx)),
                    )
                    .item(
                        MenuItem::new("Configurações", IconName::Settings)
                            .checked(route == Route::Settings)
                            .on_click(|_, cx| AppState::navigate(Route::Settings, cx)),
                    )
                    .item(
                        MenuItem::new("Recarregar o catálogo (F5)", IconName::RefreshCw).on_click(
                            move |window, cx| {
                                shell.update(cx, |this, cx| this.reload(window, cx)).ok();
                            },
                        ),
                    )
            },
        )
        .anchor(Anchor::TopRight)
    }

    /// Reads the catalogue again because the user asked, and says how it went.
    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if AppState::get(cx).api().is_none() {
            // The catalogue did not open: trying again is all there is to do.
            AppState::global(cx).update(cx, |state, cx| state.open_catalogue(cx));
            return;
        }
        if std::mem::replace(&mut self.reloading, true) {
            return;
        }
        cx.notify();
        images::forget_failures(cx);
        let request = AppState::global(cx).update(cx, |state, cx| state.fetch(cx));
        // The answer may take less than a blink, so the icon always completes a turn.
        let turn = cx.background_executor().timer(REFRESH_TURN);
        cx.spawn_in(window, async move |this, cx| {
            let result = request.await;
            turn.await;
            this.update_in(cx, |this, window, cx| {
                this.reloading = false;
                cx.notify();
                match result {
                    Ok(()) => toast::success("Catálogo atualizado", window, cx),
                    Err(error) => notify_error(error.to_string(), window, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    fn content(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let state = AppState::get(cx);
        let route = state.route;
        if route == Route::Settings {
            return self.settings.clone().into_any_element();
        }
        match state.phase.clone() {
            Phase::Loading => match (route.tab(), route.section()) {
                (Some(Tab::Profile), _) if route == Route::Profile => {
                    crate::views::insights::loading(window, cx).into_any_element()
                }
                (_, Some(Section::Diary)) => {
                    page_head::skeleton(Shape::Portrait, window).into_any_element()
                }
                (_, Some(Section::Anime | Section::Manga | Section::Comics)) => {
                    page_head::skeleton(Shape::Poster, window).into_any_element()
                }
                (_, Some(Section::Wishes)) => {
                    page_head::skeleton(Shape::Tall, window).into_any_element()
                }
                (Some(Tab::Accounts), _) if let Route::Platform(platform) = route => {
                    platforms::skeleton(platform, window).into_any_element()
                }
                _ => page_head::skeleton(Shape::Portrait, window).into_any_element(),
            },
            Phase::Failed(message) => {
                empty_state(IconName::ServerOff, "Catálogo indisponível", message)
                    .child(
                        Button::new("retry")
                            .accented()
                            .label("Tentar de novo")
                            .loading(self.reloading)
                            .on_click(cx.listener(|this, _, window, cx| this.reload(window, cx))),
                    )
                    .into_any_element()
            }
            Phase::Ready => match route {
                Route::Profile => crate::views::insights::render(window, cx),
                Route::Captures => crate::views::gallery_page::render(None, window, cx),
                Route::Gallery(group) => {
                    crate::views::gallery_page::render(Some(group), window, cx)
                }
                Route::Anime | Route::AnimeShelf(_) => self.anime.clone().into_any_element(),
                Route::AnimePage(id) => media_page::render::<Anime>(id, window, cx),
                Route::Manga | Route::MangaShelf(_) => self.manga.clone().into_any_element(),
                Route::MangaPage(id) => media_page::render::<Manga>(id, window, cx),
                Route::Comics | Route::ComicShelf(_) => self.comics.clone().into_any_element(),
                Route::ComicPage(id) => media_page::render::<Comic>(id, window, cx),
                Route::Catalogue | Route::Shelf(_) => self.diary.clone().into_any_element(),
                Route::Wishlist(_) => self.wishlist.clone().into_any_element(),
                Route::Platform(Platform::Steam) => self.steam.clone().into_any_element(),
                Route::Platform(Platform::Vndb) => self.vndb.clone().into_any_element(),
                Route::Platform(Platform::Playstation) => {
                    self.playstation.clone().into_any_element()
                }
                Route::Settings => self.settings.clone().into_any_element(),
                Route::Game(id) | Route::Wished(id) => game_page::render(id, window, cx),
            },
        }
    }
}

/// Adds a game to what the tab shows: to the wishes, or to the shelf of the diary in sight, when a
/// game can be added there. On "Zerados" it is added finished, with its playthrough. The accounts
/// bring their games by themselves, so elsewhere it is the diary.
fn add_game(wishes: bool, window: &mut Window, cx: &mut App) {
    if !wishes && AppState::get(cx).route == Route::Shelf(Shelf::Finished) {
        return AddGame::open_finished("", window, cx);
    }
    let status = if wishes {
        GameStatus::Wishlist
    } else {
        let shelf = match AppState::get(cx).route {
            Route::Shelf(shelf) => shelf.status(),
            _ => None,
        };
        shelf.unwrap_or(GameStatus::Backlog)
    };
    AddGame::open(status, window, cx);
}

/// Side of the arrows, the easiest of the small buttons to miss.
const NAV_BUTTON: f32 = 25.;

fn tab_button(tab: Tab, current: Route) -> AnyElement {
    let active = current.tab() == Some(tab);
    let label = h_flex()
        .id(tab.label())
        .h_full()
        .pl_3()
        .when(tab.sections().is_empty(), |this| this.pr_3())
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            // The menu of the tab is for the arrow beside the name.
            cx.stop_propagation();
            open_tab(tab, window, cx);
        })
        .child(tab.label());
    let tab_text = move |this: Stateful<Div>, open: bool| {
        let strong = active || open;
        this.relative()
            .h(TITLE_BAR_HEIGHT)
            .text_step(theme::BODY)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(color(if strong { theme::STRONG } else { theme::MUTED }))
            .hover(|this| this.text_color(color(theme::STRONG)))
    };
    if tab.sections().is_empty() {
        return tab_text(h_flex().id(("tab", tab as usize)), false)
            .child(label)
            .into_any_element();
    }
    Dropdown::new(
        ("tab-menu", tab as usize),
        move |is_open| {
            tab_text(h_flex().id(("tab", tab as usize)), is_open)
                .child(label)
                .child(
                    div()
                        .h_full()
                        .flex()
                        .items_center()
                        .pl_1()
                        .pr_3()
                        .cursor_pointer()
                        .child(Icon::new(IconName::ChevronDown).small()),
                )
        },
        move |_, cx| {
            let current = AppState::get(cx).route.section();
            tab.sections().iter().fold(Menu::new(), |menu, section| {
                let section = *section;
                menu.item(
                    MenuItem::new(section.label(), section.icon())
                        .checked(current == Some(section))
                        .on_click(move |_, cx| AppState::open_section(section, cx)),
                )
            })
        },
    )
    .h_full()
    .into_any_element()
}

/// On the first page of the part in sight already, a click on its tab goes back to the top.
fn open_tab(tab: Tab, window: &mut Window, cx: &mut App) {
    let route = AppState::get(cx).route;
    let home = (route.tab() == Some(tab)).then(|| route.home()).flatten();
    match home {
        Some(home) if home == route => {
            let scroll = crate::nav::scroll_of(home, cx);
            crate::motion::to_top(scroll, window, cx);
        }
        _ => AppState::open_tab(tab, cx),
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        images::begin_frame(cx);
        let route = AppState::get(cx).route;
        let (last, t) = crate::motion::changed("route", route, crate::motion::PAGE, window, cx);
        let same_page = last.is_some_and(|old| {
            (old.tab(), old.section()) == (route.tab(), route.section())
                // The images are a page of their own beside the profile, in no section.
                && old != Route::Captures
                && route != Route::Captures
                && !old.is_page_of_one()
                && !route.is_page_of_one()
        });
        let back = last.is_some_and(|old| old.is_page_of_one() || old == Route::Settings);
        let t = if same_page { 1. } else { t };
        let shift = crate::motion::distance(cx, if back { -18. } else { 18. }) * (1. - t);
        // GPUI moves the focus only to an element that tracks it, so without this a click on
        // empty space leaves the field focused.
        v_flex()
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .bg(color(theme::BACKGROUND))
            .text_color(color(theme::TEXT))
            // The side buttons of the mouse, as in a browser.
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                |_, window, cx| {
                    if !navigation_blocked(window, cx) {
                        AppState::back(cx);
                    }
                },
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                |_, window, cx| {
                    if !navigation_blocked(window, cx) {
                        AppState::forward(cx);
                    }
                },
            )
            .child(self.title_bar(window, cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .relative()
                    .overflow_hidden()
                    .when(route == Route::Settings, |this| {
                        this.child(sidebar::settings(cx))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .relative()
                            .left(shift)
                            .opacity(t)
                            .child(self.content(window, cx)),
                    )
                    .children(tiles::flight(last, t, window, cx)),
            )
            .children(theme_wave(window))
    }
}

/// The wave of a new theme: a disc of its colour that grows from where it was chosen until it
/// covers the farthest corner, fading as it goes. It takes no clicks.
fn theme_wave(window: &mut Window) -> Option<Div> {
    let wave = theme::wave()?;
    window.request_animation_frame();
    let size = window.viewport_size();
    let (x, y) = (wave.origin.x, wave.origin.y);
    let far = |near: Pixels, whole: Pixels| near.max(whole - near) / px(1.);
    let (dx, dy) = (far(x, size.width), far(y, size.height));
    let radius = px(dx.hypot(dy) * wave.progress);
    Some(
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .left(x - radius)
                    .top(y - radius)
                    .size(radius * 2.)
                    .rounded_full()
                    .border_2()
                    .border_color(wave.ring)
                    .bg(wave.fill),
            ),
    )
}

/// The buttons of the window, on Windows. The kit's close button turns red under the pointer; these
/// three are the same as the rest of the bar.
fn window_buttons(window: &Window, cx: &App) -> Option<Div> {
    if !cfg!(target_os = "windows") {
        return None;
    }
    let corner = window_corner_radii(window, cx).top_right;
    let maximize = match window.is_maximized() {
        true => IconName::WindowRestore,
        false => IconName::WindowMaximize,
    };
    Some(
        h_flex()
            // Above the area that drags the window, which would take the press otherwise.
            .occlude()
            .flex_none()
            .h_full()
            .child(window_button(
                "minimize",
                IconName::WindowMinimize,
                WindowControlArea::Min,
            ))
            .child(window_button("maximize", maximize, WindowControlArea::Max))
            .child(
                window_button("close", IconName::WindowClose, WindowControlArea::Close)
                    .rounded_tr(corner),
            ),
    )
}

/// Windows itself answers the pointer over the area, which gives snapping its menu on maximize.
fn window_button(id: &'static str, icon: IconName, area: WindowControlArea) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .w(WINDOW_BUTTON)
        .h_full()
        .items_center()
        .justify_center()
        .text_color(color(theme::TEXT))
        .hover(|style| style.bg(sheen()))
        .active(|style| style.bg(pressed()))
        .window_control_area(area)
        .child(Icon::new(icon).small())
}
