//! The notices of the app, behind the bell of the title bar: what needs the user, and what is new in
//! the wishes and the anime. And how something is told when it is found: in the app while they are in
//! it, else through Windows.

use chrono::Utc;
use gpui_kit::assets::IconName;
use gpui_kit::{prelude::*, *};

use crate::{
    config, drive, format,
    menu::{Dropdown, Menu, MenuItem},
    nav::{MediaShelf, Route, Wishes},
    news::{News, Topic, headline, message},
    state::{AppState, SettingsTab, in_main_window},
    theme::{self, TypeScale as _, color},
    toast, update,
    widgets::{artwork, bar_button},
};

/// Lines of each kind: past these, the page of the topic shows the rest.
const SHOWN: usize = 8;
const COVER: Pixels = px(28.);
/// What the notices of Windows are called, before what each is about.
const WISHES_TAG: &str = "wishes-";
const ANIME_TAG: &str = "anime-";
/// Who the notices of Windows are from. The shortcut Velopack makes has this name too, or the
/// taskbar would take the open window for another app.
pub const APP_ID: &str = "velopack.Uroboros.App";

/// Something only the user can do, there until they do it.
struct Task {
    icon: IconName,
    title: String,
    detail: &'static str,
    run: fn(&mut Window, &mut App),
}

fn tasks(cx: &App) -> Vec<Task> {
    let state = AppState::get(cx);
    let mut tasks = Vec::new();
    if let update::Phase::Ready(version) = update::phase(cx) {
        tasks.push(Task {
            icon: IconName::CircleArrowUp,
            title: format!("Uroboros {version}"),
            detail: "Já foi baixado. Clique para reiniciar nele.",
            run: update::restart,
        });
    }
    if state.integrations.playstation_expired {
        tasks.push(Task {
            icon: IconName::TriangleAlert,
            title: "O acesso à PlayStation venceu".into(),
            detail: "Troque o NPSSO para voltar a sincronizar.",
            run: |_, cx| AppState::open_settings(SettingsTab::Integrations, cx),
        });
    }
    if let Some(trouble) = drive::trouble(&state.drive, Utc::now()) {
        let (title, detail) = match trouble {
            drive::Trouble::Expired => (
                "O acesso ao Google Drive venceu",
                "Conecte de novo para o backup continuar.",
            ),
            drive::Trouble::Failing => (
                "O backup no Google Drive está falhando",
                "Faz dias que nenhum é enviado.",
            ),
        };
        tasks.push(Task {
            icon: IconName::TriangleAlert,
            title: title.into(),
            detail,
            run: |_, cx| AppState::open_settings(SettingsTab::Backup, cx),
        });
    }
    tasks
}

/// Everything told that still holds.
fn news(topic: Topic, state: &AppState) -> Vec<News> {
    match topic {
        Topic::Wishes => state.wish_news.list(state),
        Topic::Anime => state.anime_news.list(state),
    }
}

/// How many the user has not seen.
fn unseen(state: &AppState) -> usize {
    let is_new = |news: &News| news.told.is_new;
    let mut count = 0;
    // The lists are worked out from the whole library, so only when there is something.
    if state.wish_news.has_unseen() {
        count += news(Topic::Wishes, state)
            .iter()
            .filter(|n| is_new(n))
            .count();
    }
    if state.anime_news.has_unseen() {
        count += news(Topic::Anime, state)
            .iter()
            .filter(|n| is_new(n))
            .count();
    }
    count
}

/// The bell, with how many wait to be seen.
pub fn button(cx: &App) -> impl IntoElement + use<> {
    let count = unseen(AppState::get(cx)) + tasks(cx).len();
    let label = match count {
        0 => "Notificações".to_owned(),
        _ => format!("Notificações · {}", format::count(count, "nova", "novas")),
    };
    Dropdown::new(
        "notices",
        move |is_open| {
            let bell = bar_button("notices", IconName::Bell, is_open)
                .when(!is_open, |button| button.tooltip(label));
            // Beside the button and not in it: a button draws its icon over all it holds.
            div()
                .relative()
                .child(bell)
                .when(count > 0, |this| this.child(badge(count)))
        },
        |_, cx| {
            let menu = menu(cx);
            // Built before they are marked: what was new still shows its dot while the menu is open.
            AppState::global(cx).update(cx, |state, cx| state.see_news(cx));
            menu
        },
    )
    .anchor(Anchor::TopRight)
}

/// Over the corner of the bell.
fn badge(count: usize) -> Div {
    let shown = match count {
        ..=9 => count.to_string(),
        _ => "9+".into(),
    };
    div()
        .absolute()
        .top(px(1.))
        .right(px(1.))
        .min_w(px(16.))
        .h(px(16.))
        .px(px(3.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        // Apart from the bell under it.
        .border_1()
        .border_color(color(theme::SIDEBAR))
        .bg(color(theme::DANGER))
        .text_step(theme::LABEL)
        .font_weight(FontWeight::BOLD)
        .text_color(color(theme::STRONG))
        .child(shown)
}

fn menu(cx: &mut App) -> Menu {
    let menu = Menu::new().tall().min_w(px(360.));
    let menu = (tasks(cx).into_iter()).fold(menu.header("Precisa de você"), |menu, task| {
        menu.item(
            MenuItem::new(task.title, task.icon)
                .detail(task.detail)
                .on_click(task.run),
        )
    });
    let state = AppState::get(cx);
    let (anime, wishes) = (news(Topic::Anime, state), news(Topic::Wishes, state));
    let menu = lines(menu, "Animes", Topic::Anime, anime);
    let menu = lines(menu, "Lista de desejos", Topic::Wishes, wishes);
    let menu = match menu.is_empty() {
        true => menu.item(
            MenuItem::new("Nada de novo por aqui", IconName::BellOff)
                .detail("Promoções, lançamentos e episódios novos aparecem aqui."),
        ),
        false => menu,
    };
    menu.separator().item(
        MenuItem::new("Escolher o que avisar", IconName::Settings2)
            .on_click(|_, cx| AppState::open_settings(SettingsTab::General, cx)),
    )
}

fn lines(menu: Menu, title: &'static str, topic: Topic, news: Vec<News>) -> Menu {
    let rest = news.len().saturating_sub(SHOWN);
    let now = Utc::now();
    let menu = (news.into_iter().take(SHOWN)).fold(menu.header(title), |menu, news| {
        let when = format::ago(news.told.at, now);
        let cover = news.cover.clone();
        menu.item(
            MenuItem::new(news.title.clone(), IconName::Bell)
                .detail(format!("{} · {when}", news.line()))
                .picture(move |cx| {
                    artwork(
                        &cover.title,
                        cover.url.as_deref(),
                        cover.explicit,
                        cover.shape,
                        COVER,
                        cx,
                    )
                    .flex_none()
                    .into_any_element()
                })
                .unread(news.told.is_new)
                .on_click(move |window, cx| news.opens.open(window, cx)),
        )
    });
    match rest {
        0 => menu,
        _ => menu.item(
            MenuItem::new(format!("E mais {rest}"), IconName::Ellipsis)
                .on_click(move |_, cx| open(topic, cx)),
        ),
    }
}

/// Where the user follows a topic.
fn open(topic: Topic, cx: &mut App) {
    let route = match topic {
        Topic::Wishes => Route::Wishlist(Wishes::All),
        Topic::Anime => Route::AnimeShelf(MediaShelf::Current),
    };
    AppState::navigate(route, cx);
}

/// Tells the user what was just found, all of one topic: in the app while they are in it, else
/// through Windows. The bell keeps it either way.
pub fn tell(news: Vec<News>, cx: &mut App) {
    let (Some((title, about)), Some(first)) = (headline(&news), news.first()) else {
        return;
    };
    let topic = first.what.topic();
    let mut is_in_use = false;
    in_main_window(cx, |window, cx| {
        is_in_use = window.is_window_active();
        // A Mac, where the app only runs to be worked on, takes notices from a bundle alone.
        if (is_in_use || !cfg!(windows))
            && let Some(message) = message(&news)
        {
            // One opens its own page, several that of the topic.
            let one = (news.len() == 1).then(|| first.opens.clone());
            let show = move |window: &mut Window, cx: &mut App| match &one {
                Some(opens) => opens.open(window, cx),
                None => open(topic, cx),
            };
            toast::news(message, show, window, cx);
        }
    });
    // A copy started only to be tried must not speak for the installed one.
    if cfg!(windows) && !is_in_use && !config::is_overridden() {
        let tag = match topic {
            Topic::Wishes => WISHES_TAG,
            Topic::Anime => ANIME_TAG,
        };
        cx.show_system_notification(SystemNotification {
            tag: format!("{tag}{}", first.key).into(),
            title: title.into(),
            body: about.into(),
            actions: Vec::new(),
        });
    }
}

/// Names the app to Windows and answers the clicks on its notices. Before the first window opens.
pub fn init(cx: &mut App) {
    if !cfg!(windows) {
        return;
    }
    cx.set_app_identity(APP_ID, "Uroboros");
    cx.on_system_notification_response(|response, cx| {
        let topic = if response.tag.starts_with(WISHES_TAG) {
            Topic::Wishes
        } else if response.tag.starts_with(ANIME_TAG) {
            Topic::Anime
        } else {
            return;
        };
        in_main_window(cx, |window, _| crate::bring_to_front(window));
        open(topic, cx);
    });
}
