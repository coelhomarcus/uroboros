//! Identity and current play. Reuse catalogue covers and their visibility rules.
use super::{Stats, detail};
use crate::{
    format,
    hint::Hint as _,
    images::{self, Cache, ImageSize},
    motion, profile,
    state::{AppState, SettingsTab},
    theme::{self, TypeScale as _, color},
    views::up_next,
    widgets::{self, Button, Glassy as _, section_title},
};
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{Anime, Comic, Film, Game, Manga, Series};

const HEADER: Pixels = px(140.);

fn background(stats: Option<&Stats>, cx: &mut App) -> Div {
    let state = AppState::get(cx);
    let mut art = Vec::new();
    // What is going on now first, then whatever there is.
    let of = |url, explicit| (explicit, url);
    let playing = (stats.iter().flat_map(|s| &s.playing)).filter_map(|&id| state.game(id));
    let watching = (stats.iter().flat_map(|s| &s.watch.current)).filter_map(|&id| state.anime(id));
    let reading = (stats.iter().flat_map(|s| &s.reading.current)).filter_map(|&id| state.manga(id));
    let issues = (stats.iter().flat_map(|s| &s.issues.current)).filter_map(|&id| state.comic(id));
    let films = (stats.iter().flat_map(|s| &s.screenings.current)).filter_map(|&id| state.film(id));
    let series = (stats.iter().flat_map(|s| &s.viewing.current)).filter_map(|&id| state.series(id));
    let game = |game: &'_ Game| of(game.data.cover_url.clone(), game.data.cover_explicit);
    let anime = |anime: &'_ Anime| of(anime.data.cover_url.clone(), anime.data.cover_explicit);
    let manga = |manga: &'_ Manga| of(manga.data.cover_url.clone(), manga.data.cover_explicit);
    let comic = |comic: &'_ Comic| of(comic.data.cover_url.clone(), comic.data.cover_explicit);
    let film = |film: &'_ Film| of(film.data.cover_url.clone(), film.data.cover_explicit);
    let one = |one: &'_ Series| of(one.data.cover_url.clone(), one.data.cover_explicit);
    let covers = (playing.map(game))
        .chain(watching.map(anime))
        .chain(reading.map(manga))
        .chain(issues.map(comic))
        .chain(films.map(film))
        .chain(series.map(one))
        .chain(state.library.games.iter().map(game))
        .chain(state.library.anime.iter().map(anime))
        .chain(state.library.manga.iter().map(manga))
        .chain(state.library.comics.iter().map(comic))
        .chain(state.library.films.iter().map(film))
        .chain(state.library.series.iter().map(one));
    for (explicit, url) in covers {
        if explicit && !state.config.show_explicit_covers {
            continue;
        }
        if let Some(url) = &url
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
        let count = |icon, n: usize, many: &'static str, one: &'static str| {
            h_flex()
                .gap_1p5()
                .child(
                    Icon::new(icon)
                        .size(px(15.))
                        .text_color(color(theme::MUTED)),
                )
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(theme::STRONG))
                        .child(n.to_string()),
                )
                .child(
                    div()
                        .text_color(color(theme::MUTED))
                        .child(if n == 1 { one } else { many }),
                )
        };
        h_flex()
            // In a small window they take two lines.
            .flex_wrap()
            .gap_x_5()
            .gap_y_1()
            .child(count(IconName::Gamepad2, stats.collection, "jogos", "jogo"))
            .child(count(IconName::Trophy, total, "zerados", "zerado"))
            .child(count(
                IconName::Layers,
                stats.systems,
                "sistemas",
                "sistema",
            ))
            // One who only plays is not told of what they do not follow.
            .when(stats.watch.collection > 0, |el| {
                el.child(count(
                    IconName::Tv,
                    stats.watch.collection,
                    "animes",
                    "anime",
                ))
            })
            .when(stats.reading.collection > 0, |el| {
                let manga = stats.reading.collection;
                el.child(count(IconName::BookOpen, manga, "mangás", "mangá"))
            })
            .when(stats.issues.collection > 0, |el| {
                let comics = stats.issues.collection;
                el.child(count(
                    IconName::BookImage,
                    comics,
                    "quadrinhos",
                    "quadrinho",
                ))
            })
            .when(stats.screenings.collection > 0, |el| {
                let films = stats.screenings.collection;
                el.child(count(IconName::Film, films, "filmes", "filme"))
            })
            .when(stats.viewing.collection > 0, |el| {
                let series = stats.viewing.collection;
                el.child(count(IconName::MonitorPlay, series, "séries", "série"))
            })
    } else {
        h_flex().child(widgets::placeholder().w(px(220.)).h(px(20.)))
    };
    widgets::glass(h_flex())
        .relative()
        .flex_none()
        .h(HEADER)
        .rounded(theme::RADIUS_XL)
        .overflow_hidden()
        .child(background(stats, cx))
        .child(
            h_flex()
                .relative()
                .w_full()
                .px_6()
                .gap_5()
                .child(
                    // Glass, as every piece of the app, and no ring of colour around it.
                    widgets::glass(div())
                        .size(px(88.))
                        .flex_none()
                        .p(px(3.))
                        .rounded_full()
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
                                    .text_ellipsis()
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

/// What is being played, as the queue under it shows its games: a row of covers, the latest first
/// and the games in rotation after them, each named under the pointer.
pub(super) fn now_playing(stats: &Stats, cx: &mut App) -> Div {
    let state = AppState::get(cx);
    let mut ongoing: Vec<&uroboros_shared::Game> = (state.library.games.iter())
        .filter(|game| game.data.status == Some(uroboros_shared::GameStatus::Ongoing))
        .collect();
    ongoing.sort_by_key(|game| std::cmp::Reverse(game.updated_at));
    let ids: Vec<i64> = (stats.playing.iter().copied())
        .chain(ongoing.into_iter().map(|game| game.id))
        .collect();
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
                    .label("Ver na Biblioteca")
                    .on_click(|_, _, cx| crate::views::diary::show_playing(cx)),
            )
        });
    let body = if ids.is_empty() {
        v_flex()
            .h(up_next::ROW)
            .justify_center()
            .items_center()
            .gap_2()
            .child(
                Icon::new(IconName::Gamepad2)
                    .size(px(30.))
                    .text_color(color(theme::SUCCESS)),
            )
            .child(widgets::block_title("Nada em andamento"))
            .child(detail("Um jogo entra aqui ao ir para “Jogando”."))
            .into_any_element()
    } else {
        let covers: Vec<AnyElement> = (ids.iter())
            .map(|&id| cover_tile(id, cx).into_any_element())
            .collect();
        div()
            .id("playing-row")
            .overflow_x_scroll()
            .child(h_flex().h(up_next::ROW).gap(up_next::GAP).children(covers))
            .into_any_element()
    };
    // As tight as the cards of the profile it sits among.
    widgets::panel()
        .flex_none()
        .p_4()
        .gap_3()
        .child(heading)
        .child(body)
}

/// A game being played: its cover alone, its name under the pointer.
fn cover_tile(id: i64, cx: &mut App) -> impl IntoElement + use<> {
    let Some(game) = AppState::get(cx).game(id).map(|game| game.data.clone()) else {
        return div().into_any_element();
    };
    let title = game.title.clone();
    div()
        .id(("playing-cover", id as u64))
        .flex_none()
        .w(up_next::COVER)
        .rounded(theme::RADIUS)
        .cursor_pointer()
        .hover(|el| el.opacity(0.88))
        .hint(title)
        .on_click(move |_, _, cx| AppState::open_game(id, cx))
        .child(widgets::cover(&game, up_next::COVER, cx))
        .into_any_element()
}
