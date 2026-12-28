//! Annual summaries, with current backlog coverage kept separate from dated playthroughs.
use super::{
    CARD, Stats, card, detail,
    stats::{Counted, Length},
    year::Year,
};
use crate::{
    format,
    hint::Hint as _,
    motion,
    nav::Group,
    state::AppState,
    systems,
    theme::{self, TypeScale as _, color},
    widgets::{self, section_title},
};
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::Completion;

const MONTHS: [&str; 12] = [
    "Jan", "Fev", "Mar", "Abr", "Mai", "Jun", "Jul", "Ago", "Set", "Out", "Nov", "Dez",
];
/// Of the bars of the months, and of the notes, which share their card with a line of numbers.
const PLOT: Pixels = px(112.);
const NOTES_PLOT: Pixels = px(84.);

pub(super) fn heading(icon: IconName, title: impl Into<SharedString>, tint: Hsla) -> Div {
    h_flex()
        .gap_2()
        .child(Icon::new(icon).size(px(17.)).text_color(tint))
        .child(section_title(title))
}

fn bar(
    id: &'static str,
    n: usize,
    peak: usize,
    tint: Hsla,
    plot: Pixels,
    width: Pixels,
) -> impl IntoElement {
    div()
        .id(id)
        .w(width)
        .flex_none()
        .child(motion::draw(move |w, cx| {
            let ratio = motion::value(
                "height",
                n as f32 / peak.max(1) as f32,
                motion::EMPHASIS,
                w,
                cx,
            );
            div()
                .w_full()
                .h(if ratio > 0. {
                    (plot * ratio).max(px(3.))
                } else {
                    px(0.)
                })
                .rounded_t(theme::RADIUS_XS)
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(tint, 0.),
                    linear_color_stop(tint.opacity(0.55), 1.),
                ))
        }))
}

/// Between the parts of a bar, so that they are told apart by more than colour.
const PART_GAP: Pixels = px(2.);

/// What was finished each month of the year, a bar each: the games, then each kind of media over
/// them.
pub(super) fn monthly(s: &Stats, width: Pixels) -> Div {
    let of_month = |month: usize| Group::ALL.map(|group| (group, s.year(group).months[month]));
    let total = |month: usize| -> usize { of_month(month).iter().map(|(_, n)| n).sum() };
    let high = (0..12).map(total).max().unwrap_or_default();
    let step = high.div_ceil(4).max(1);
    let axis = px(22.);
    let thickness = px(20.);
    let grid = v_flex()
        .absolute()
        .inset_0()
        .justify_between()
        .children((0..=4).rev().map(|i| {
            h_flex()
                .relative()
                .h(px(1.))
                .child(
                    detail((i * step).to_string())
                        .text_step(theme::LABEL)
                        .absolute()
                        .left_0()
                        .top(-theme::LABEL.line * 0.5),
                )
                .child(div().ml(axis).flex_1().h(px(1.)).bg(widgets::sheen()))
        }));
    let plot = h_flex().relative().h(PLOT).child(grid).pl(axis).children(
        MONTHS.into_iter().enumerate().map(|(i, m)| {
            let parts = of_month(i);
            // From the top down: the last there is ends the bar, and has its round corners.
            let top = parts.iter().rposition(|(_, n)| *n > 0);
            let segments = (parts.iter().enumerate()).rev().map(|(index, (group, n))| {
                segment(
                    *group,
                    *n,
                    step * 4,
                    thickness,
                    top == Some(index),
                    // Over another part of the bar, not over the axis.
                    parts[..index].iter().any(|(_, n)| *n > 0),
                )
            });
            let said = match total(i) {
                0 => "nada".to_owned(),
                _ => (parts.iter().filter(|(_, n)| *n > 0))
                    .map(|(group, n)| {
                        let (one, many) = group.done_apart();
                        format::count(*n, one, many)
                    })
                    .collect::<Vec<_>>()
                    .join(" · "),
            };
            h_flex()
                .id(("month", i))
                .flex_1()
                .h_full()
                .relative()
                .items_end()
                .justify_center()
                .rounded(theme::RADIUS_XS)
                .hover(|el| el.bg(widgets::sheen()))
                .child(v_flex().flex_none().children(segments))
                .child(
                    detail(m)
                        .text_step(theme::LABEL)
                        .absolute()
                        .top(PLOT + px(6.))
                        .left_0()
                        .w_full()
                        .text_center(),
                )
                .hint(format!("{m} · {said}"))
        }),
    );
    let legend = Group::ALL.map(|group| {
        let (one, many) = group.done_apart();
        h_flex()
            .gap_1p5()
            .child(
                div()
                    .size(px(8.))
                    .rounded(px(2.))
                    .bg(theme::group_color(group)),
            )
            .child(detail(format::count(s.year(group).total(), one, many)))
    });
    card(width, CARD)
        .gap_0()
        .justify_between()
        .child(
            h_flex()
                .justify_between()
                .child(heading(
                    IconName::CalendarDays,
                    "Concluídos por mês",
                    color(theme::TEXT),
                ))
                .child(h_flex().gap_4().children(legend)),
        )
        .child(plot.mb(px(22.)))
}

/// The part of a bar that one kind takes, growing to its height.
fn segment(
    group: Group,
    n: usize,
    peak: usize,
    width: Pixels,
    is_top: bool,
    is_over: bool,
) -> impl IntoElement {
    div().id(group.label()).child(motion::draw(move |w, cx| {
        let share = n as f32 / peak.max(1) as f32;
        let share = motion::value("height", share, motion::EMPHASIS, w, cx);
        // The gap under it comes out of its own height, so that the bar still reads true on the axis.
        let gap = if is_over { PART_GAP } else { px(0.) };
        let height = PLOT * share;
        div()
            .w(width)
            .h(if share > 0. {
                height.max(px(3.))
            } else {
                px(0.)
            })
            .when(share > 0., |el| el.pb(gap))
            .child(
                div()
                    .size_full()
                    .when(is_top, |el| el.rounded_t(theme::RADIUS_XS))
                    .bg(theme::group_color(group)),
            )
    }))
}

pub(super) fn ratings(s: &Year, width: Pixels) -> Div {
    let n = s.ratings.iter().sum();
    let gold = color(theme::GOLD);
    let peak = s.ratings.iter().max().copied().unwrap_or_default();
    let bars =
        h_flex()
            .items_end()
            .flex_1()
            .gap_1()
            .children(s.ratings.iter().copied().enumerate().map(|(i, count)| {
                v_flex()
                    .id(("rating-column", i))
                    .flex_1()
                    .gap_1()
                    .items_center()
                    .rounded(theme::RADIUS_XS)
                    .hover(|el| el.bg(widgets::sheen()))
                    .child(
                        div()
                            .text_step(theme::LABEL)
                            .text_color(gold)
                            .child(if count > 0 {
                                count.to_string()
                            } else {
                                String::new()
                            }),
                    )
                    .child(bar("count", count, peak, gold, NOTES_PLOT, px(10.)))
                    .child(detail((i + 1).to_string()))
                    .hint(format!(
                        "Nota {} · {}",
                        i + 1,
                        format::count(count, "avaliação", "avaliações")
                    ))
            }));
    card(width, CARD)
        .child(
            h_flex()
                .justify_between()
                .gap_2()
                .child(heading(IconName::StarFill, "Notas", gold))
                .child(
                    detail(if n > 0 {
                        format!(
                            "Média {} · {}",
                            s.average(),
                            format::count(n, "nota", "notas")
                        )
                    } else {
                        format::count(n, "nota", "notas")
                    })
                    .truncate(),
                ),
        )
        .when(n > 0, |el| el.child(bars))
        .when(n == 0, |el| {
            el.child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(widgets::stars(0, px(21.)))
                    .child(detail("Sem avaliações neste ano.")),
            )
        })
}

/// The systems of the games, who published the comics, made the films and showed the series, the
/// formats of the rest.
pub(super) fn kinds(group: Group, s: &Year, width: Pixels) -> Div {
    let title = match group {
        Group::Games => "Zerados por sistema",
        Group::Anime | Group::Manga => "Formatos",
        Group::Films => "Produtoras",
        Group::Series => "Canais",
        Group::Comics => "Editoras",
    };
    ranking(
        group,
        IconName::Layers,
        title,
        &s.kinds,
        group == Group::Games,
        width,
    )
}

pub(super) fn makers(group: Group, s: &Year, width: Pixels) -> Div {
    let (icon, title) = match group {
        Group::Games => (IconName::Wrench, "Desenvolvedoras"),
        Group::Anime => (IconName::Clapperboard, "Estúdios"),
        Group::Films => (IconName::Clapperboard, "Direção"),
        Group::Series => (IconName::Clapperboard, "Criação"),
        Group::Manga | Group::Comics => (IconName::PenTool, "Autores"),
    };
    ranking(group, icon, title, &s.makers, false, width)
}

fn ranking(
    group: Group,
    icon: IconName,
    title: &'static str,
    rows: &[(String, usize)],
    system: bool,
    width: Pixels,
) -> Div {
    let max = rows.first().map_or(1, |r| r.1);
    card(width, CARD)
        .child(heading(icon, title, color(theme::ACCENT)))
        .when(rows.is_empty(), |el| {
            el.child(detail(format!("Sem {} com esse dado.", group.done().1)))
        })
        .children(rows.iter().enumerate().map(|(i, (label, n))| {
            let name = if system {
                systems::label(&label.clone().into())
            } else {
                label.clone().into()
            };
            v_flex()
                .id((title, i))
                .gap_1()
                .child(
                    h_flex()
                        .gap_2()
                        .children(system.then(|| widgets::system_icon(label)).flatten())
                        .child(div().flex_1().truncate().child(name))
                        .child(detail(n.to_string())),
                )
                .child(widgets::meter(
                    *n as f32 / max as f32,
                    color(theme::ACCENT).opacity(0.65),
                ))
        }))
}

/// How far the playthroughs of the year went. Those that do not say are counted apart, so that a
/// year recorded before it could be said does not read as a year of stories alone.
pub(super) fn completion(s: &Stats, width: Pixels) -> Div {
    let total = s.games.total();
    let said: usize = s.completion.iter().sum();
    let most = s
        .completion
        .iter()
        .copied()
        .max()
        .unwrap_or_default()
        .max(1);
    let tint = color(theme::GOLD);
    let rows = Completion::ALL
        .into_iter()
        .zip(s.completion)
        .map(|(level, n)| {
            let label = format::completion(level);
            v_flex()
                .id(("completion", level as usize))
                .gap_1()
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().truncate().child(label))
                        .child(detail(n.to_string())),
                )
                .child(widgets::meter(n as f32 / most as f32, tint.opacity(0.65)))
                .hint(format!(
                    "{label} · {}",
                    format::count(n, "zerado", "zerados")
                ))
        });
    card(width, CARD)
        .child(heading(IconName::Trophy, "Até onde foi", tint))
        .when(said == 0, |el| {
            el.child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .child(detail("Os zerados do ano não dizem até onde foram.").text_center()),
            )
        })
        .when(said > 0, |el| el.child(v_flex().gap_1p5().children(rows)))
        .child(div().flex_1())
        .when(said > 0 && said < total, |el| {
            el.child(detail(format!(
                "{} sem dizer",
                format::count(total - said, "zerado", "zerados")
            )))
        })
}

/// What is left to play now, whatever the year: it stands beside the year as the other side of it.
pub(super) fn backlog(s: &Stats, width: Pixels) -> Div {
    card(width, CARD)
        .child(heading(
            IconName::Clock,
            "Backlog atual",
            color(theme::TEXT),
        ))
        .child(
            div()
                .text_step(theme::HEADING)
                .font_weight(FontWeight::SEMIBOLD)
                .child(if s.timed == 0 {
                    format::count(s.backlog, "jogo", "jogos")
                } else {
                    format!(
                        "≈ {}",
                        format::hours(s.seconds.min(u64::from(u32::MAX - 900)) as u32)
                    )
                }),
        )
        .when(s.backlog > 0, |el| {
            el.child(widgets::meter(
                s.timed as f32 / s.backlog as f32,
                theme::status_color(uroboros_shared::GameStatus::Backlog),
            ))
        })
        .child(detail(if s.backlog == 0 {
            "Nenhum jogo pendente".to_owned()
        } else if s.timed == 0 {
            "Sem estimativas de duração".to_owned()
        } else {
            format!(
                "História principal · {} de {} jogos com estimativa",
                s.timed, s.backlog
            )
        }))
}

/// "312 episódios", "1040 capítulos e 12 volumes", "96h 30min": how long some anime, manga or comics
/// are together.
fn length(group: Group, length: Length) -> String {
    let parts = usize::try_from(length.parts).unwrap_or(usize::MAX);
    let volumes = usize::try_from(length.volumes).unwrap_or(usize::MAX);
    let (one, many) = match group {
        Group::Manga => ("capítulo", "capítulos"),
        Group::Comics => ("edição", "edições"),
        Group::Films | Group::Series => {
            return format::runtime(u32::try_from(length.parts).unwrap_or(u32::MAX));
        }
        Group::Games | Group::Anime => ("episódio", "episódios"),
    };
    let volumes = format::count(volumes, "volume", "volumes");
    match (length.parts, length.volumes) {
        (_, 0) => format::count(parts, one, many),
        (0, _) => volumes,
        _ => format!("{} e {volumes}", format::count(parts, one, many)),
    }
}

/// What one that says nothing of its length leaves out.
fn how_long(group: Group) -> &'static str {
    match group {
        Group::Films | Group::Series => "quanto dura",
        _ => "quantos são ao todo",
    }
}

fn lead(text: String) -> Div {
    div()
        .text_step(theme::HEADING)
        .font_weight(FontWeight::SEMIBOLD)
        .truncate()
        .child(text)
}

/// What the user wants to watch or read, whatever the year, as [`backlog`] is of the games.
pub(super) fn wanted(group: Group, s: &Counted, width: Pixels) -> Div {
    let title = match group {
        Group::Manga | Group::Comics => "Quero ler",
        Group::Games | Group::Anime | Group::Films | Group::Series => "Quero assistir",
    };
    let (one, many) = group.names();
    let count = format::count(s.wanted, one, many);
    let known = s.wanted_length.known;
    let how_long = how_long(group);
    card(width, CARD)
        .child(heading(IconName::Bookmark, title, color(theme::TEXT)))
        .child(lead(match known {
            0 => count.clone(),
            _ => format!("≈ {}", length(group, s.wanted_length)),
        }))
        .when(s.wanted > 0, |el| {
            el.child(widgets::meter(
                known as f32 / s.wanted as f32,
                theme::status_color(uroboros_shared::GameStatus::Backlog),
            ))
        })
        .child(detail(match (s.wanted, known) {
            (0, _) => "Nada na fila".to_owned(),
            (_, 0) => format!("{} diz {how_long}", group.agree("Nenhum", "Nenhuma")),
            (all, known) => format!("{known} de {} com o total", format::count(all, one, many)),
        }))
}

/// How much was watched or read in the year, and the longest of it.
pub(super) fn amount(group: Group, s: &Counted, year: &Year, width: Pixels, cx: &App) -> Div {
    let state = AppState::get(cx);
    let (one, many) = group.done();
    let title = match group {
        Group::Manga | Group::Comics => "Quanto foi lido",
        Group::Games | Group::Anime | Group::Films | Group::Series => "Quanto foi assistido",
    };
    let longest = s.longest.and_then(|(id, total)| {
        let name = match group {
            Group::Manga => &state.manga(id)?.data.title,
            Group::Comics => &state.comic(id)?.data.title,
            Group::Films => &state.film(id)?.data.title,
            Group::Series => &state.series(id)?.data.title,
            Group::Games | Group::Anime => &state.anime(id)?.data.title,
        };
        let total = match group {
            Group::Films | Group::Series => format::runtime(total),
            _ => total.to_string(),
        };
        let longest = group.agree("Mais longo", "Mais longa");
        Some(format!("{longest}: {name} · {total}"))
    });
    let unknown = s.year_length.unknown;
    card(width, CARD)
        .child(heading(IconName::Trophy, title, color(theme::GOLD)))
        .when(year.total() == 0, |el| {
            el.child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .child(detail(format!("Sem {many} neste ano."))),
            )
        })
        .when(year.total() > 0, |el| {
            el.child(lead(match s.year_length.known {
                0 => format::count(year.total(), one, many),
                _ => length(group, s.year_length),
            }))
            .child(detail(format!(
                "Em {}, de {}",
                format::count(year.total(), one, many),
                format::count(year.titles, "título", "títulos"),
            )))
            .children(longest.map(|text| detail(text).truncate()))
            .child(div().flex_1())
            .when(unknown > 0, |el| {
                el.child(detail(format!(
                    "{} sem dizer {}",
                    format::count(unknown, one, many),
                    how_long(group)
                )))
            })
        })
}

#[cfg(test)]
mod tests {
    use super::{Group, Length, length};

    #[test]
    fn says_chapters_and_volumes_apart() {
        let of = |parts, volumes| Length {
            parts,
            volumes,
            ..Length::default()
        };
        assert_eq!(length(Group::Anime, of(1, 0)), "1 episódio");
        assert_eq!(length(Group::Manga, of(327, 0)), "327 capítulos");
        assert_eq!(length(Group::Manga, of(0, 12)), "12 volumes");
        assert_eq!(length(Group::Comics, of(12, 0)), "12 edições");
        assert_eq!(length(Group::Films, of(148, 0)), "2h 28min");
        assert_eq!(length(Group::Series, of(2790, 0)), "46h 30min");
        assert_eq!(
            length(Group::Manga, of(327, 12)),
            "327 capítulos e 12 volumes"
        );
    }
}
