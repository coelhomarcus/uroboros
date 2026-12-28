//! "Amigos": who of the friends is there now, those playing first, on a row of cards. Read again
//! every minute with those of their window, which has them all.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{Friend, Platform, Presence};

use super::detail;
use crate::{
    format,
    hint::Hint as _,
    state::{AppState, Friends},
    theme::{self, TypeScale as _, color},
    views::friends::{self, Group},
    widgets::{self, Button, Glassy as _, glass, panel, platform_icon, section_title},
};

const CARD_WIDTH: Pixels = px(228.);
const CARD_HEIGHT: Pixels = px(64.);
const GAP: Pixels = px(12.);
/// Of the whole panel, for the block that holds its place while the profile loads: its padding and
/// edge, its title, the gap under it and the row.
pub const SECTION_HEIGHT: Pixels = px(16. * 2. + 2. + 28. + 12. + 64.);
/// Cards in the row: past these, the window of friends has them.
const SHOWN: usize = 24;
/// With nobody there, those last seen stand in for them.
const LAST_SEEN: usize = 8;

/// `None` when no account with friends is connected.
pub fn section(cx: &mut App) -> Option<Div> {
    let state = AppState::get(cx);
    // While they are read, the accounts say whether any may come: the card must not show and go.
    let is_connected = state.integrations.steam || state.integrations.playstation;
    if !friends::any_account(state) || (state.friends == Friends::Pending && !is_connected) {
        return None;
    }
    let read = state.friends.clone();
    let everybody = friends::everybody(&read);
    let playing = friends::members(Group::Playing, &everybody);
    let online = friends::members(Group::Online, &everybody);
    let summary = summary(playing.len(), online.len(), everybody.len());
    let mut shown: Vec<_> = playing.into_iter().chain(online).take(SHOWN).collect();
    if shown.is_empty() {
        shown = last_seen(&everybody);
    }
    let body = if read == Friends::Pending {
        h_flex()
            .h(CARD_HEIGHT)
            .gap(GAP)
            .overflow_hidden()
            .children((0..4).map(|_| {
                widgets::placeholder()
                    .flex_none()
                    .rounded(theme::RADIUS_LG)
                    .w(CARD_WIDTH)
                    .h(CARD_HEIGHT)
            }))
            .into_any_element()
    } else if shown.is_empty() {
        // Why, when an account says it; else there is nobody to show.
        let problems = friends::notes(&read);
        v_flex()
            .h(CARD_HEIGHT)
            .justify_center()
            .overflow_hidden()
            .map(|el| match problems.is_empty() {
                true => el.child(detail("Nenhum amigo nas contas conectadas.")),
                false => el.children(problems),
            })
            .into_any_element()
    } else {
        let cards: Vec<AnyElement> = (shown.into_iter())
            .map(|(platform, friend)| card(platform, &friend, cx).into_any_element())
            .collect();
        div()
            .id("friends-row")
            .overflow_x_scroll()
            .child(h_flex().h(CARD_HEIGHT).gap(GAP).children(cards))
            .into_any_element()
    };
    Some(
        panel()
            .flex_none()
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .h(theme::CONTROL_HEIGHT)
                    .child(
                        Icon::new(IconName::Users)
                            .size(px(17.))
                            .text_color(color(theme::ACCENT)),
                    )
                    .child(section_title("Amigos"))
                    .child(detail(summary))
                    .child(div().flex_1())
                    .child(
                        Button::new("all-friends")
                            .glassy()
                            .label("Ver todos")
                            // The main window is being updated, and its place is needed to open
                            // the other.
                            .on_click(|_, _, cx| cx.defer(friends::open)),
                    ),
            )
            .child(body),
    )
}

/// "2 jogando · 5 online de 40".
fn summary(playing: usize, online: usize, total: usize) -> String {
    match (playing, online + playing) {
        _ if total == 0 => String::new(),
        (_, 0) => format!(
            "ninguém online de {}",
            format::count(total, "amigo", "amigos")
        ),
        (0, present) => format!("{present} online de {total}"),
        (playing, present) => format!("{playing} jogando · {present} online de {total}"),
    }
}

/// The latest first. Those who hide when they were there are left to the window.
fn last_seen(everybody: &[(Platform, Friend)]) -> Vec<(Platform, Friend)> {
    let mut seen: Vec<_> = (everybody.iter())
        .filter(|(_, friend)| friend.last_seen.is_some())
        .cloned()
        .collect();
    seen.sort_by_key(|(_, friend)| std::cmp::Reverse(friend.last_seen));
    seen.truncate(LAST_SEEN);
    seen
}

/// A friend and what they are doing. When what they play is in the catalogue, a click opens it.
fn card(platform: Platform, friend: &Friend, cx: &mut App) -> impl IntoElement + use<> {
    let is_playing = friend.game.is_some() && friend.presence != Presence::Offline;
    let doing = friends::activity(friend);
    let said = format!("{} · {doing}", friend.name);
    let face = friends::face(friend, cx);
    friends::item(glass(h_flex()), platform, friend, cx)
        .w(CARD_WIDTH)
        .h(CARD_HEIGHT)
        .px_3()
        .gap_3()
        .rounded(theme::RADIUS_LG)
        .hover(widgets::lit)
        .hint(said)
        .child(face)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_step(theme::CAPTION)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(theme::STRONG))
                        .child(friend.name.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_step(theme::LABEL)
                        .text_color(color(if is_playing {
                            theme::SUCCESS
                        } else {
                            theme::MUTED
                        }))
                        .child(doing),
                ),
        )
        .child(
            platform_icon(platform)
                .size_3p5()
                .flex_none()
                .text_color(color(theme::MUTED)),
        )
}

#[cfg(test)]
mod tests {
    use super::summary;

    #[test]
    fn says_how_many_are_there() {
        assert_eq!(summary(2, 3, 40), "2 jogando · 5 online de 40");
        assert_eq!(summary(0, 3, 40), "3 online de 40");
        assert_eq!(summary(0, 0, 1), "ninguém online de 1 amigo");
        assert_eq!(summary(0, 0, 0), "");
    }
}
