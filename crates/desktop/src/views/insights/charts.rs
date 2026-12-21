//! Annual summaries, with current backlog coverage kept separate from dated playthroughs.
use super::{CARD, Stats, card, detail};
use crate::{
    format,
    hint::Hint as _,
    motion, systems,
    theme::{self, TypeScale as _, color},
    views::playthrough_fields::completion_label,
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

/// The games finished each month of the year, a bar each.
pub(super) fn monthly(s: &Stats, width: Pixels) -> Div {
    let high = s.finished.iter().copied().max().unwrap_or_default();
    let step = high.div_ceil(4).max(1);
    let tint = color(theme::SUCCESS);
    let axis = px(22.);
    // The card spans the page when there is room: the bars and the names of the months widen.
    let wide = width > px(480.);
    let thickness = if wide { px(20.) } else { px(10.) };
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
            let f = s.finished[i];
            h_flex()
                .id(("month", i))
                .flex_1()
                .h_full()
                .relative()
                .items_end()
                .justify_center()
                .rounded(theme::RADIUS_XS)
                .hover(|el| el.bg(widgets::sheen()))
                .child(bar("finished", f, step * 4, tint, PLOT, thickness))
                .child(
                    detail(if wide { m } else { &m[..1] })
                        .text_step(theme::LABEL)
                        .absolute()
                        .top(PLOT + px(6.))
                        .left_0()
                        .w_full()
                        .text_center(),
                )
                .hint(format!("{m} · {}", format::count(f, "zerado", "zerados")))
        }),
    );
    card(width, CARD)
        .gap_0()
        .justify_between()
        .child(
            h_flex()
                .justify_between()
                .child(heading(IconName::CalendarDays, "Zerados por mês", tint))
                .child(detail(format::count(
                    s.finished.iter().sum(),
                    "zerado",
                    "zerados",
                ))),
        )
        .child(plot.mb(px(22.)))
}

pub(super) fn ratings(s: &Stats, width: Pixels) -> Div {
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

pub(super) fn ranking(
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
            el.child(detail("Sem zerados com esse dado."))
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
    let total: usize = s.finished.iter().sum();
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
            let label = completion_label(level);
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
