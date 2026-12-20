//! Identity and current play. Reuse catalogue covers and their visibility rules.
use super::{Stats, detail};
use crate::{
    format,
    hint::Hint as _,
    images::{self, Cache, ImageSize},
    motion, profile,
    state::{AppState, SettingsTab},
    theme::{self, TypeScale as _, color},
    widgets::{self, Button, Glassy as _, section_title},
};
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::{prelude::*, *};

const HEADER: Pixels = px(140.);
/// The corners of the cards of the profile, rounder than elsewhere, as a console's.
pub(super) const ROUND: Pixels = px(18.);
/// Of the covers of the games being played, which the row shows as large as a console's home.
pub(super) const TILE: Pixels = px(200.);
/// Of the row: its title, the gap and the covers.
pub(super) const NOW_PLAYING: Pixels = px(28. + 12. + 200.);

fn background(playing: &[i64], cx: &mut App) -> Div {
    let state = AppState::get(cx);
    let mut art = Vec::new();
    for game in playing
        .iter()
        .filter_map(|&id| state.game(id))
        .chain(&state.library.games)
    {
        if game.data.cover_explicit && !state.config.show_explicit_covers {
            continue;
        }
        if let Some(url) = &game.data.cover_url
            && !art.contains(url)
        {
            art.push(url.clone());
            if art.len() == 6 {
                break;
            }
        }
    }
    // GPUI clips descendants to a rectangle. Round each painted layer at the
    // inner edge of the glass, including the last cover when it fades in.
    let radius = theme::RADIUS_XL - theme::HAIRLINE;
    let shade = color(theme::BACKGROUND);
    let pictures = art
        .into_iter()
        .enumerate()
        .rev()
        .map(|(index, url)| {
            let image = Cache::Covers.load(&url, ImageSize::Cover, cx);
            div()
                .flex_1()
                .h_full()
                .min_w_0()
                .overflow_hidden()
                .children(image.map(|image| {
                    motion::draw(move |w, cx| {
                        let t = images::arrival(&image, cx);
                        if t < 1. {
                            w.request_animation_frame()
                        }
                        img(image)
                            .size_full()
                            .when(index == 0, |image| {
                                image.rounded_tr(radius).rounded_br(radius)
                            })
                            .object_fit(ObjectFit::Cover)
                            .opacity(t * 0.82)
                    })
                }))
        })
        .collect::<Vec<_>>();
    div()
        .absolute()
        .inset_0()
        .rounded(radius)
        .bg(widgets::tinted(theme::PRIMARY, theme::glow() * 0.48))
        .child(
            h_flex()
                .absolute()
                .right_0()
                .top_0()
                .h_full()
                .w(relative(0.68))
                .gap(px(2.))
                .children(pictures),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(radius)
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(shade, 0.35),
                    linear_color_stop(shade.opacity(0.12), 0.9),
                )),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(radius)
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(shade.opacity(0.08), 0.1),
                    linear_color_stop(shade.opacity(0.8), 1.),
                )),
        )
}

pub(super) fn header(me: &profile::Profile, stats: Option<&Stats>, cx: &mut App) -> Div {
    let state = AppState::get(cx);
    let shown = profile::shown(me, &state.profiles);
    let accounts = profile::accounts(me, &state.profiles)
        .iter()
        .map(|account| {
            div()
                .id(("profile-account", account.platform as usize))
                .child(widgets::platform_icon(account.platform).size(px(18.)))
                .hint(format!(
                    "{} · {}",
                    format::platform(account.platform),
                    account.name
                ))
        })
        .collect::<Vec<_>>();
    let total = state.library.finished.len();
    let picture = match shown.picture {
        profile::Shows::Initial => h_flex()
            .size_full()
            .justify_center()
            .rounded_full()
            .bg(widgets::accent())
            .text_step(theme::HEADING)
            .font_weight(FontWeight::BOLD)
            .child(shown.name.chars().next().unwrap_or('?').to_string())
            .into_any_element(),
        _ => widgets::profile_picture(&shown, cx),
    };
    let numbers = if let Some(stats) = stats {
        // As the chips of a console's user page: each number on a tint of its own.
        let count = |icon, n, one, many, tone: Hsla| {
            h_flex()
                .gap_1p5()
                .px_3()
                .py_1()
                .rounded_full()
                .bg(tone.opacity(0.16))
                .border_1()
                .border_color(tone.opacity(0.35))
                .child(Icon::new(icon).size(px(14.)).text_color(tone))
                .child(
                    div()
                        .text_step(theme::CAPTION)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(theme::STRONG))
                        .child(format::count(n, one, many)),
                )
        };
        h_flex()
            .gap_2()
            .child(count(
                IconName::Gamepad2,
                stats.collection,
                "jogo",
                "jogos",
                color(theme::ACCENT),
            ))
            .child(count(
                IconName::Trophy,
                total,
                "zerado",
                "zerados",
                color(theme::SUCCESS),
            ))
            .child(count(
                IconName::Layers,
                stats.systems,
                "sistema",
                "sistemas",
                color(theme::GOLD),
            ))
    } else {
        h_flex().child(widgets::placeholder().w(px(220.)).h(px(20.)))
    };
    widgets::glass(h_flex())
        .relative()
        .flex_none()
        .h(HEADER)
        .rounded(ROUND)
        .overflow_hidden()
        .child(background(stats.map_or(&[], |s| s.playing.as_slice()), cx))
        .child(
            h_flex()
                .relative()
                .w_full()
                .px_6()
                .gap_5()
                .child(
                    div()
                        .size(px(92.))
                        .flex_none()
                        .p(px(4.))
                        .rounded_full()
                        .border_3()
                        .border_color(color(theme::ACCENT))
                        .bg(color(theme::RAISED))
                        .child(picture),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .mr(px(140.))
                        .gap_1p5()
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    div()
                                        .truncate()
                                        .text_step(theme::HEADING)
                                        .text_color(color(theme::STRONG))
                                        .font_weight(FontWeight::BOLD)
                                        .child(shown.name),
                                )
                                .children(accounts),
                        )
                        .when(!me.bio.is_empty(), |el| {
                            el.child(
                                div()
                                    .max_w(px(500.))
                                    .line_clamp(2)
                                    .text_step(theme::BODY)
                                    .child(me.bio.clone()),
                            )
                        })
                        .child(numbers),
                )
                .child(
                    div()
                        .absolute()
                        .right_4()
                        .top_0()
                        .rounded(theme::RADIUS)
                        .bg(color(theme::BACKGROUND).opacity(0.8))
                        .child(
                            Button::new("edit")
                                .glassy()
                                .icon(IconName::Pencil)
                                .label("Editar perfil")
                                .on_click(|_, _, cx| {
                                    AppState::open_settings(SettingsTab::Profile, cx)
                                }),
                        ),
                ),
        )
}

/// What is being played, as a console's home shows its games: the latest large, with its name,
/// where and since when, and the others as covers beside it. Games in rotation come after.
pub(super) fn now_playing(stats: &Stats, width: Pixels, cx: &mut App) -> Div {
    let state = AppState::get(cx);
    let mut ongoing: Vec<&uroboros_shared::Game> = (state.library.games.iter())
        .filter(|game| game.data.status == Some(uroboros_shared::GameStatus::Ongoing))
        .collect();
    ongoing.sort_by_key(|game| std::cmp::Reverse(game.updated_at));
    let ids: Vec<i64> = (stats.playing.iter().copied())
        .chain(ongoing.into_iter().map(|game| game.id))
        .collect();
    let cover = TILE * 3. / 4.;
    let featured = (cover * 2.6).floor();
    let gap = px(14.);
    let room = width - featured - gap;
    let fits = ((room + gap) / (cover + gap)).floor().max(0.) as usize;
    let rest = ids.len().saturating_sub(1);
    // The last place says how many more there are when they do not fit.
    let shown = if rest > fits {
        fits.saturating_sub(1)
    } else {
        rest
    };
    let more = rest - shown;
    let heading = h_flex()
        .h(theme::CONTROL_HEIGHT)
        .gap_2()
        .child(
            Icon::new(IconName::Play)
                .size(px(17.))
                .text_color(color(theme::SUCCESS)),
        )
        .child(section_title("Jogando agora"))
        .child(detail(ids.len().to_string()))
        .child(div().flex_1())
        .when(!ids.is_empty(), |el| {
            el.child(
                Button::new("all-playing")
                    .glassy()
                    .label("Ver no Backlog")
                    .on_click(|_, _, cx| crate::views::diary::show_playing(cx)),
            )
        });
    let Some(&first) = ids.first() else {
        return v_flex().flex_none().w(width).gap_3().child(heading).child(
            widgets::glass(v_flex())
                .h(TILE)
                .rounded(ROUND)
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    Icon::new(IconName::Gamepad2)
                        .size(px(30.))
                        .text_color(color(theme::MUTED)),
                )
                .child(detail(
                    "Nenhum jogo em andamento. Um jogo entra aqui ao ir para \"Jogando\".",
                )),
        );
    };
    let mut tiles: Vec<AnyElement> = vec![featured_tile(first, featured, cx).into_any_element()];
    for &id in ids.iter().skip(1).take(shown) {
        tiles.push(cover_tile(id, cover, cx).into_any_element());
    }
    if more > 0 {
        tiles.push(
            widgets::glass(v_flex())
                .id("more-playing")
                .flex_none()
                .w(cover)
                .h(TILE)
                .rounded(ROUND)
                .items_center()
                .justify_center()
                .gap_1()
                .cursor_pointer()
                .hover(|el| el.bg(widgets::sheen()))
                .on_click(|_, _, cx| crate::views::diary::show_playing(cx))
                .child(
                    div()
                        .text_step(theme::HEADING)
                        .font_weight(FontWeight::BOLD)
                        .text_color(color(theme::STRONG))
                        .child(format!("+{more}")),
                )
                .child(detail("Ver todos"))
                .into_any_element(),
        );
    }
    v_flex()
        .flex_none()
        .w(width)
        .gap_3()
        .child(heading)
        .child(h_flex().gap(gap).items_start().children(tiles))
}

/// The game played last, large: its cover beside its name, where it is played, since when and for
/// how long the accounts say.
fn featured_tile(id: i64, width: Pixels, cx: &mut App) -> impl IntoElement + use<> {
    let state = AppState::get(cx);
    let Some(game) = state.game(id).cloned() else {
        return div().into_any_element();
    };
    let minutes: i64 = (state.platform_games_of(id))
        .map(|account| account.playtime_minutes.max(0))
        .sum();
    let status = game.data.status;
    let system =
        (game.data.platform.clone()).map(|code| crate::systems::label(&code.into()).to_string());
    let since = game
        .data
        .started_on
        .map(|date| format!("Desde {}", format::date(date)));
    let hours = (minutes > 0).then(|| format!("{} jogadas", format::hours((minutes * 60) as u32)));
    let cover = widgets::cover(&game.data, TILE * 3. / 4., cx);
    let title = game.data.title.clone();
    widgets::glass(h_flex())
        .id(("now-playing", id as u64))
        .flex_none()
        .w(width)
        .h(TILE)
        .rounded(ROUND)
        .overflow_hidden()
        .border_2()
        .border_color(color(theme::ACCENT))
        .cursor_pointer()
        .hover(|el| el.bg(widgets::sheen()))
        .on_click(move |_, _, cx| AppState::open_game(id, cx))
        .child(cover.flex_none().rounded(px(0.)))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .p_4()
                .gap_1p5()
                .justify_end()
                .children(status.map(widgets::status_badge))
                .child(
                    div()
                        .text_step(theme::SUBHEADING)
                        .font_weight(FontWeight::BOLD)
                        .text_color(color(theme::STRONG))
                        .line_clamp(2)
                        .child(title),
                )
                .children(system.map(|system| detail(system).truncate()))
                .children(since.map(|since| detail(since).truncate()))
                .children(hours.map(|hours| detail(hours).truncate())),
        )
        .into_any_element()
}

/// Another game being played: its cover alone, its name under the pointer.
fn cover_tile(id: i64, width: Pixels, cx: &mut App) -> impl IntoElement + use<> {
    let Some(game) = AppState::get(cx).game(id).map(|game| game.data.clone()) else {
        return div().into_any_element();
    };
    let title = game.title.clone();
    div()
        .id(("playing-cover", id as u64))
        .flex_none()
        .w(width)
        .h(TILE)
        .rounded(ROUND)
        .overflow_hidden()
        .cursor_pointer()
        .hover(|el| el.opacity(0.88))
        .hint(title)
        .on_click(move |_, _, cx| AppState::open_game(id, cx))
        .child(widgets::cover(&game, width, cx).size_full().rounded(ROUND))
        .into_any_element()
}
