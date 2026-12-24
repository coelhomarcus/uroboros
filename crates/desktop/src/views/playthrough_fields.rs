//! The fields that describe a finished playthrough, shared by the dialogs that record one.

use gpui_kit::assets::IconName;
use gpui_kit::base::motion::{Spring, spring};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use std::time::{Duration, Instant};

use crate::{
    menu::{Measured, measure},
    motion,
    theme::{self, TypeScale as _, color},
    views::date_field::DateField,
    widgets::{Button, Glassy as _, accent_outline, field, glass, live_star, star_fill},
};

const STAR_SIZE: Pixels = px(42.);
const STAR_GAP: Pixels = px(6.);

/// Split each gap at its midpoint. The two halves of every star meet at
/// its visual centre, and every point on the track has a rating.
fn rating_at(x: Pixels) -> u8 {
    let slot = (x + STAR_GAP * 0.5) / (STAR_SIZE + STAR_GAP);
    (slot * 2.).floor().clamp(0., 9.) as u8 + 1
}

/// How long the stars take to light up one after the other, and each to land.
const CASCADE: Duration = Duration::from_millis(560);
const STAR_DELAY: f32 = 0.09;
const STAR_LANDS: f32 = 0.5;
/// Of what a full rating sets off.
const FANFARE: Duration = Duration::from_millis(900);
/// The number and the word beside the stars, whatever they say: the stars must not move with them.
const VERDICT: Pixels = px(104.);
const VERDICT_HEIGHT: Pixels = px(54.);

/// What each point says, for a number alone is hard to choose.
fn verdict(rating: u8) -> &'static str {
    match rating {
        0 | 1 => "Horrível",
        2 => "Péssimo",
        3 => "Ruim",
        4 => "Fraco",
        5 => "Mediano",
        6 => "Legal",
        7 => "Bom",
        8 => "Muito bom",
        9 => "Excelente",
        _ => "Obra-prima",
    }
}

/// The rating a key gives, for one who is at the stars: the arrows move by a point, a digit is it, and
/// 0 is ten.
fn rating_by_key(key: &str, now: Option<u8>) -> Option<u8> {
    let now = now.unwrap_or_default();
    match key {
        "left" | "down" => Some(now.saturating_sub(1).max(1)),
        "right" | "up" => Some((now + 1).min(10)),
        "0" => Some(10),
        _ => key.parse::<u8>().ok().filter(|rating| *rating <= 9),
    }
}

/// How far the star `index` is in its landing, when `t` of the cascade has gone.
fn landing(t: f32, index: u8) -> f32 {
    ((t - STAR_DELAY * f32::from(index)) / STAR_LANDS).clamp(0., 1.)
}

/// Five stars, where each half is one point of ten.
pub struct RatingPicker {
    pub rating: Option<u8>,
    /// The rating under the pointer, shown before it is chosen.
    hovered: Option<u8>,
    /// When the rating was last given. The value is saved at once: what moves only answers it.
    given: Option<Instant>,
    focus: Option<FocusHandle>,
}

impl RatingPicker {
    pub fn new(rating: Option<u8>) -> Self {
        Self {
            rating,
            hovered: None,
            given: None,
            focus: None,
        }
    }

    fn preview(&mut self, next: Option<u8>, cx: &mut Context<Self>) {
        if self.hovered != next {
            self.hovered = next;
            cx.notify();
        }
    }

    fn give(&mut self, rating: u8, cx: &mut Context<Self>) {
        self.rating = Some(rating);
        self.given = Some(Instant::now());
        self.hovered = None;
        cx.notify();
    }
}

impl Render for RatingPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus = (self.focus)
            .get_or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let is_focused = focus.is_focused(window);
        let shown = self.hovered.or(self.rating);
        let is_full = shown == Some(10);
        let cascade = motion::once(self.given, CASCADE, window, cx);
        // The last star the rating reaches is where the sparks come from.
        let last = self.rating.map(|rating| rating.saturating_sub(1) / 2);
        let fanfare = (self.rating == Some(10))
            .then(|| motion::once(self.given, FANFARE, window, cx))
            .flatten();
        let tint = {
            let (_, t) = motion::changed("full", is_full, motion::NORMAL, window, cx);
            let gold = if is_full { t } else { 1. - t };
            color(theme::ACCENT).blend(color(theme::GOLD).opacity(gold))
        };
        let under = self.hovered.map(|rating| rating.saturating_sub(1) / 2);
        let stars = (0..5_u8)
            .map(|index| {
                let fill = star_fill(index, shown.unwrap_or_default());
                let fill = if cx.reduce_motion() {
                    fill
                } else {
                    motion::value((index as usize, "fill"), fill, motion::PRESS, window, cx)
                };
                // The star under the pointer rises, and those it lights rise a little with it.
                let raised = match under {
                    Some(under) if under == index => 1.,
                    Some(under) if under > index => 0.35,
                    _ => 0.,
                };
                let raised = spring::<f32>(
                    (index as usize, "raised"),
                    raised,
                    Spring::new(motion::NORMAL).with_damping(0.55),
                    window,
                    cx,
                );
                let is_lit = last.is_some_and(|last| index <= last);
                let kick =
                    (cascade.filter(|_| is_lit)).map_or(0., |t| motion::kick(landing(t, index)));
                let scale = 1. + 0.14 * raised + 0.34 * kick;
                let lift = motion::distance(cx, -3. * raised - 7. * kick);
                let sparks = cascade
                    .filter(|_| last == Some(index))
                    .map(|t| landing(t, index))
                    .filter(|t| *t > 0. && *t < 1.)
                    .map(|t| motion::sparks(t, 34., 10, tint));
                // Only the painted star moves. The pointer stays on a stationary track.
                div().size(STAR_SIZE).flex_none().relative().child(
                    live_star(fill, STAR_SIZE, scale, tint)
                        .top(lift)
                        .children(sparks),
                )
            })
            .collect::<Vec<_>>();
        let bounds = Measured::default();
        let over = bounds.clone();
        let moving = bounds.clone();
        let picker = h_flex()
            .id("rating-track")
            .relative()
            .flex_none()
            .gap(STAR_GAP)
            .cursor_pointer()
            .children(stars)
            .children(fanfare.map(|t| motion::sparks(t, 130., 34, color(theme::GOLD))))
            .child(measure(bounds.clone()))
            .on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
                let preview =
                    hovered.then(|| rating_at(window.mouse_position().x - over.get().origin.x));
                this.preview(preview, cx);
            }))
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                this.preview(
                    Some(rating_at(event.position.x - moving.get().origin.x)),
                    cx,
                );
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.give(rating_at(event.position().x - bounds.get().origin.x), cx);
            }));
        let label = match shown {
            Some(rating) => v_flex()
                .items_end()
                .child(
                    h_flex()
                        .items_baseline()
                        .gap_1()
                        .child(
                            div()
                                .text_step(theme::HEADING)
                                .font_weight(FontWeight::BOLD)
                                .text_color(if is_full {
                                    color(theme::GOLD)
                                } else {
                                    color(theme::STRONG)
                                })
                                .child(motion::counter(rating.to_string())),
                        )
                        .child(div().text_color(color(theme::MUTED)).child("de 10")),
                )
                .child(
                    div()
                        .text_step(theme::CAPTION)
                        .text_color(color(theme::MUTED))
                        .child(verdict(rating)),
                ),
            None => v_flex()
                .items_end()
                .text_color(color(theme::MUTED))
                .child("Dê uma nota"),
        };
        glass(h_flex())
            .id("rating")
            .relative()
            .px_4()
            .py_2()
            .gap_3()
            .rounded(theme::RADIUS_LG)
            .track_focus(&focus)
            .when(is_focused, |el| el.border_color(accent_outline()))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                if let Some(rating) = rating_by_key(&event.keystroke.key, this.rating) {
                    cx.stop_propagation();
                    this.give(rating, cx);
                }
            }))
            .children(fanfare.map(|t| motion::sweep((t * 1.3).min(1.), 0.2)))
            .child(picker)
            .child(div().flex_1())
            .child(
                label
                    .flex_none()
                    .w(VERDICT)
                    .h(VERDICT_HEIGHT)
                    .justify_center(),
            )
            .children(self.rating.map(|_| {
                Button::new("clear-rating")
                    .glassy()
                    .compact()
                    .icon(IconName::X)
                    .tooltip("Tirar a nota")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.rating = None;
                        this.given = None;
                        this.hovered = None;
                        cx.notify();
                    }))
            }))
    }
}

pub fn playthrough_dates(started_on: &Entity<DateField>, finished_on: &Entity<DateField>) -> Div {
    h_flex()
        .items_end()
        .gap_3()
        .child(field("Início", started_on.clone()).flex_1().min_w_0())
        .child(field("Término", finished_on.clone()).flex_1().min_w_0())
}

#[cfg(test)]
mod tests {
    use super::{STAR_GAP, STAR_SIZE, landing, px, rating_at, rating_by_key};

    #[test]
    fn keys_rate_within_ten() {
        assert_eq!(rating_by_key("right", None), Some(1));
        assert_eq!(rating_by_key("right", Some(10)), Some(10));
        assert_eq!(rating_by_key("left", Some(1)), Some(1));
        assert_eq!(rating_by_key("7", Some(2)), Some(7));
        assert_eq!(rating_by_key("0", None), Some(10));
        assert_eq!(rating_by_key("tab", Some(5)), None);
        assert_eq!(rating_by_key("12", Some(5)), None);
    }

    #[test]
    fn every_star_lands_before_the_cascade_ends() {
        for index in 0..5 {
            assert_eq!(landing(0., index), 0.);
            assert_eq!(landing(1., index), 1.);
        }
        assert!(landing(0.3, 0) > landing(0.3, 1));
    }

    #[test]
    fn picker_preserves_half_points() {
        for rating in 0..=10 {
            let total: f32 = (0..5).map(|index| super::star_fill(index, rating)).sum();
            assert_eq!(total * 2., f32::from(rating));
        }
    }

    #[test]
    fn moving_between_stars_never_resets_the_rating() {
        let pitch = STAR_SIZE + STAR_GAP;
        for index in 0..5_u8 {
            let centre = pitch * f32::from(index) + STAR_SIZE * 0.5;
            assert_eq!(rating_at(centre - px(0.1)), index * 2 + 1);
            assert_eq!(rating_at(centre), index * 2 + 2);
            if index < 4 {
                let middle = centre + pitch * 0.5;
                assert_eq!(rating_at(middle - px(0.1)), index * 2 + 2);
                assert_eq!(rating_at(middle), index * 2 + 3);
            }
        }
        assert_eq!(rating_at(px(-1.)), 1);
        assert_eq!(rating_at(pitch * 5.), 10);
    }
}
