//! What is new in the wishes, behind a button of the title bar that is there only while there is
//! something the user has not seen, and the notice given when it is found.

use gpui_kit::assets::IconName;
use gpui_kit::{prelude::*, *};

use crate::{
    config,
    menu::{Dropdown, Menu, MenuItem},
    nav::{Route, Wishes},
    state::{AppState, in_main_window},
    toast,
    widgets::{Glassy as _, bar_button, bar_icons},
    wish_news::{News, What, headline, message},
};

/// Lines of each kind: past these, the wishes themselves show the rest.
const SHOWN: usize = 8;
/// What the notices of Windows about the wishes are called, before their number.
const TAG: &str = "wishes-";
/// Who the notices of Windows are from. The shortcut Velopack makes has this name too, or the
/// taskbar would take the open window for another app.
pub const APP_ID: &str = "velopack.Uroboros.App";

/// The button, while something is new.
pub fn button(cx: &App) -> Option<impl IntoElement + use<>> {
    let state = AppState::get(cx);
    let count = state.wish_news.list(state).len();
    if count == 0 {
        return None;
    }
    let label = match count {
        1 => "1 novidade na Lista de desejos".to_owned(),
        _ => format!("{count} novidades na Lista de desejos"),
    };
    Some(
        Dropdown::new(
            "wish-news",
            move |is_open| {
                bar_button("wish-news", bar_icons::NEWS)
                    .accented()
                    .when(!is_open, |button| button.tooltip(label))
            },
            |_, cx| {
                let state = AppState::get(cx);
                let (launches, sales): (Vec<News>, Vec<News>) = (state.wish_news.list(state))
                    .into_iter()
                    .partition(|news| matches!(news.what, What::Launch { .. }));
                let menu = Menu::new().min_w(px(300.));
                let menu = lines(menu, "Lançamentos", launches, IconName::CalendarCheck);
                let menu = lines(menu, "Em promoção", sales, IconName::Tag);
                menu.separator()
                    .item(
                        MenuItem::new("Abrir a Lista de desejos", IconName::Heart)
                            .on_click(|_, cx| open_wishes(cx)),
                    )
                    .item(
                        MenuItem::new("Marcar tudo como visto", IconName::CheckCheck).on_click(
                            |_, cx| {
                                AppState::global(cx)
                                    .update(cx, |state, cx| state.dismiss_wish_news(None, cx))
                            },
                        ),
                    )
            },
        )
        .anchor(Anchor::TopRight),
    )
}

fn lines(menu: Menu, title: &'static str, news: Vec<News>, icon: IconName) -> Menu {
    let rest = news.len().saturating_sub(SHOWN);
    let menu = (news.into_iter().take(SHOWN)).fold(menu.header(title), |menu, news| {
        let label = format!("{} · {}", news.title, news.detail());
        menu.item(MenuItem::new(label, icon).on_click(move |window, cx| see(&news, window, cx)))
    });
    match rest {
        0 => menu,
        _ => menu.item(
            MenuItem::new(format!("E mais {rest}"), IconName::Ellipsis)
                .on_click(|_, cx| open_wishes(cx)),
        ),
    }
}

/// Opens what is new, which is not from then on.
fn see(news: &News, window: &mut Window, cx: &mut App) {
    AppState::global(cx).update(cx, |state, cx| {
        state.dismiss_wish_news(Some(&news.key), cx);
    });
    news.opens.open(window, cx);
}

fn open_wishes(cx: &mut App) {
    AppState::navigate(Route::Wishlist(Wishes::All), cx);
}

/// Tells the user what was just found: in the app while they are in it, else through Windows. The
/// button of the title bar keeps it either way.
pub fn tell(news: Vec<News>, cx: &mut App) {
    let Some((title, about)) = headline(&news) else {
        return;
    };
    let mut is_in_use = false;
    in_main_window(cx, |window, cx| {
        is_in_use = window.is_window_active();
        // A Mac, where the app only runs to be worked on, takes notices from a bundle alone.
        if (is_in_use || !cfg!(windows))
            && let Some(message) = message(&news)
        {
            // One opens its own page, several the wishes.
            let one = (news.len() == 1).then(|| news[0].clone());
            let open = move |window: &mut Window, cx: &mut App| match &one {
                Some(news) => see(news, window, cx),
                None => open_wishes(cx),
            };
            toast::news(message, open, window, cx);
        }
    });
    // A copy started only to be tried must not speak for the installed one.
    if cfg!(windows) && !is_in_use && !config::is_overridden() {
        cx.show_system_notification(SystemNotification {
            tag: format!("{TAG}{}", news[0].key).into(),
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
        if response.tag.starts_with(TAG) {
            in_main_window(cx, |window, _| crate::bring_to_front(window));
            open_wishes(cx);
        }
    });
}
