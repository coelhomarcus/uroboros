//! Motion shared by controls and pages. State lives on the rendered element,
//! so it follows its key and goes away with the view, including virtual rows.
use gpui_kit::base::{
    self,
    motion::{self, ReducedMotion, Transition},
};
use gpui_kit::{prelude::*, *};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

pub const PRESS: Duration = Duration::from_millis(70);
pub const FAST: Duration = Duration::from_millis(120);
pub const NORMAL: Duration = Duration::from_millis(180);
pub const MEDIUM: Duration = Duration::from_millis(220);
pub const PAGE: Duration = Duration::from_millis(280);
pub const EMPHASIS: Duration = Duration::from_millis(350);
/// The glass of the page of a game taking the colour of its art: slow, as a light changing.
pub const TINT: Duration = Duration::from_millis(900);
/// The new theme crossing the window from where it was chosen.
pub const WAVE: Duration = Duration::from_millis(700);

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Auto,
    Full,
    Reduced,
    Off,
}
impl Global for Mode {}

impl Mode {
    pub const ALL: [Self; 4] = [Self::Auto, Self::Full, Self::Reduced, Self::Off];
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Automático",
            Self::Full => "Completas",
            Self::Reduced => "Reduzidas",
            Self::Off => "Desativadas",
        }
    }
    pub fn apply(self, cx: &mut App) {
        use base::ReduceMotionPreference::*;
        cx.set_global(self);
        base::set_reduce_motion_preference(
            match self {
                Self::Auto => System,
                Self::Full => Allow,
                Self::Reduced | Self::Off => Reduce,
            },
            cx,
        );
        cx.refresh_windows();
    }

    fn timing(self, reduced: bool, duration: Duration) -> Duration {
        match self {
            Self::Off => Duration::ZERO,
            _ if reduced => duration.min(Duration::from_millis(90)),
            _ => duration,
        }
    }
}

pub fn duration(cx: &App, normal: Duration) -> Duration {
    cx.try_global::<Mode>()
        .copied()
        .unwrap_or_default()
        .timing(cx.reduce_motion(), normal)
}

pub fn distance(cx: &App, pixels: f32) -> Pixels {
    px(if cx.reduce_motion() { 0. } else { pixels })
}

pub fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

/// Goes a little past its end and comes back, for what lands with some weight.
pub fn back(t: f32) -> f32 {
    const PAST: f32 = 1.5;
    let rest = t.clamp(0., 1.) - 1.;
    1. + (PAST + 1.) * rest.powi(3) + PAST * rest.powi(2)
}

/// Out and back in one go, strongest early: how a thing answers a hit. From 0 to 0.
pub fn kick(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    (t * std::f32::consts::PI).sin() * (1. - t * 0.5)
}

/// How far a one-off that began at `start` is, from 0 to 1, asking for the frames it needs. `None`
/// when it is over, or when nothing should move.
pub fn once(start: Option<Instant>, time: Duration, window: &Window, cx: &App) -> Option<f32> {
    let time = duration(cx, time);
    if cx.reduce_motion() || time.is_zero() {
        return None;
    }
    let part = start?.elapsed().as_secs_f32() / time.as_secs_f32();
    if part >= 1. {
        return None;
    }
    window.request_animation_frame();
    Some(part)
}

/// Pixels thrown from the middle of what it is put in, which must have a size: the logo is pixel art,
/// and so are its sparks. `t` is how far they went, and `reach` how far they go.
pub fn sparks(t: f32, reach: f32, count: usize, tint: Hsla) -> Div {
    let out = 1. - (1. - t).powi(3);
    div()
        .absolute()
        .left(relative(0.5))
        .top(relative(0.5))
        .children((0..count).map(|index| {
            // The golden angle spreads any number of them evenly.
            let angle = index as f32 * 2.4;
            let radius = reach * (0.55 + 0.15 * (index % 4) as f32) * out;
            let size = if index % 3 == 0 { 4. } else { 3. };
            let fall = reach * 0.5 * t * t;
            div()
                .absolute()
                .size(px(size))
                .left(px(angle.cos() * radius - size / 2.))
                .top(px(angle.sin() * radius - size / 2. + fall))
                .bg(tint.opacity(1. - t * t))
        }))
}

/// A band of light that crosses what it is put in once, from left to right. It is faint at both ends,
/// where the corners are round and it is not.
pub fn sweep(t: f32, strength: f32) -> Div {
    const BAND: f32 = 0.34;
    let light = |amount: f32| crate::theme::color(crate::theme::STRONG).opacity(amount);
    let peak = strength * (t * std::f32::consts::PI).sin().powi(2);
    let half = |from: f32, to: f32| {
        div().h_full().flex_1().bg(linear_gradient(
            90.,
            linear_color_stop(light(from), 0.),
            linear_color_stop(light(to), 1.),
        ))
    };
    div().absolute().inset_0().overflow_hidden().child(
        div()
            .absolute()
            .top_0()
            .h_full()
            .w(relative(BAND))
            .left(relative(-BAND + (1. + BAND) * t))
            .flex()
            .child(half(0., peak))
            .child(half(peak, 0.)),
    )
}

/// A scalar channel can reverse while the pointer is moving.
pub fn value(
    id: impl Into<motion::TransitionId>,
    target: f32,
    time: Duration,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let policy = Transition::new(duration(cx, time))
        .ease(ease)
        .reduced_motion(ReducedMotion::Continue);
    motion::transition(id, target, policy, window, cx)
}

type Painter = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;
#[derive(IntoElement)]
struct Draw(Painter);

impl RenderOnce for Draw {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        (self.0)(window, cx)
    }
}

/// Sample a channel under its parent's element id.
pub fn draw<E: IntoElement>(
    f: impl FnOnce(&mut Window, &mut App) -> E + 'static,
) -> impl IntoElement {
    Draw(Box::new(move |w, cx| f(w, cx).into_any_element()))
}

struct Change<T> {
    previous: Option<T>,
    current: T,
    started: Instant,
}

/// Changes only, never an animation on every redraw or scroll into view.
pub fn changed<T: Clone + PartialEq + 'static>(
    id: impl Into<ElementId>,
    target: T,
    time: Duration,
    window: &mut Window,
    cx: &mut App,
) -> (Option<T>, f32) {
    let now = Instant::now();
    let state = window.use_keyed_state(id, cx, |_, _| Change {
        previous: None,
        current: target.clone(),
        started: now,
    });
    let time = duration(cx, time);
    state.update(cx, |s, _| {
        if target != s.current {
            s.previous = Some(std::mem::replace(&mut s.current, target));
            s.started = now;
        }
        let elapsed = now.saturating_duration_since(s.started);
        if s.previous.is_some() && elapsed < time {
            window.request_animation_frame();
            (
                s.previous.clone(),
                ease(elapsed.as_secs_f32() / time.as_secs_f32()),
            )
        } else {
            s.previous = None;
            (None, 1.)
        }
    })
}

pub fn enter(id: impl Into<ElementId>, time: Duration, window: &mut Window, cx: &mut App) -> f32 {
    let start = window.use_keyed_state(id, cx, |_, _| Instant::now());
    let time = duration(cx, time);
    let elapsed = start.read(cx).elapsed();
    if elapsed >= time {
        return 1.;
    }
    window.request_animation_frame();
    ease(elapsed.as_secs_f32() / time.as_secs_f32())
}

pub fn counter(text: impl Into<SharedString>) -> impl IntoElement {
    let text = text.into();
    draw(move |window, cx| {
        let (old, t) = changed("number", text.clone(), NORMAL, window, cx);
        let shift = distance(cx, 5.);
        div()
            .relative()
            .overflow_hidden()
            .children(old.map(|v| div().absolute().top(-shift * t).opacity(1. - t).child(v)))
            .child(
                div()
                    .relative()
                    .top(shift * (1. - t))
                    .opacity(t)
                    .child(text),
            )
    })
}

#[derive(Default)]
pub struct Pointer {
    pub over: bool,
    pub down: bool,
}

pub fn pointer(window: &mut Window, cx: &mut App) -> (Entity<Pointer>, f32, f32) {
    let state = window.use_keyed_state("pointer", cx, |_, _| Pointer::default());
    let over = state.read(cx).over;
    let down = state.read(cx).down;
    let light = value("light", u8::from(over) as f32, FAST, window, cx);
    let press = motion::spring(
        "press",
        u8::from(down) as f32,
        motion::Spring::new(if down { PRESS } else { NORMAL }).with_damping(0.78),
        window,
        cx,
    );
    (state, light, press)
}

pub fn track(element: Stateful<Div>, state: Entity<Pointer>) -> Stateful<Div> {
    let hover = state.clone();
    let down = state.clone();
    element
        .on_hover(move |over, window, cx| {
            hover.update(cx, |p, _| {
                p.over = *over;
                p.down &= *over;
            });
            window.refresh();
        })
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            down.update(cx, |p, _| p.down = true);
            window.refresh();
        })
        .on_mouse_up(MouseButton::Left, move |_, window, cx| {
            state.update(cx, |p, _| p.down = false);
            window.refresh();
        })
}

/// Any wheel or scrollbar movement cancels this trip on the next frame.
pub fn to_top(scroll: ScrollHandle, window: &mut Window, cx: &mut App) {
    fn step(
        scroll: ScrollHandle,
        from: Point<Pixels>,
        expected: Point<Pixels>,
        start: Instant,
        w: &mut Window,
        cx: &mut App,
    ) {
        if scroll.offset() != expected {
            return;
        }
        let duration = duration(cx, PAGE);
        if cx.reduce_motion() || start.elapsed() >= duration {
            scroll.set_offset(Point::default());
        } else {
            let t = ease(start.elapsed().as_secs_f32() / duration.as_secs_f32());
            let next = point(from.x, from.y * (1. - t));
            scroll.set_offset(next);
            w.on_next_frame(move |w, cx| step(scroll, from, next, start, w, cx));
        }
        w.refresh();
    }
    let from = scroll.offset();
    step(scroll, from, from, Instant::now(), window, cx);
}

#[cfg(test)]
mod tests {
    use super::{Mode, NORMAL};
    #[test]
    fn easing_has_exact_endpoints_and_never_reverses() {
        assert_eq!(super::ease(-0.1), 0.);
        assert_eq!(super::ease(1.1), 1.);
        let mut last = 0.;
        for n in 0..=100 {
            let eased = super::ease(n as f32 / 100.);
            assert!((last..=1.).contains(&eased));
            last = eased;
        }
    }
    #[test]
    fn what_kicks_ends_where_it_began_and_what_lands_ends_in_place() {
        assert!(super::kick(0.).abs() < 1e-6 && super::kick(1.).abs() < 1e-6);
        assert!(super::kick(0.4) > 0.5);
        assert!(super::back(0.).abs() < 1e-6 && (super::back(1.) - 1.).abs() < 1e-6);
        assert!((0..100).any(|n| super::back(n as f32 / 100.) > 1.));
    }
    #[test]
    fn reduced_motion_caps_fades_and_off_skips_even_fades() {
        assert_eq!(Mode::Auto.timing(false, NORMAL), NORMAL);
        assert_eq!(Mode::Reduced.timing(true, NORMAL).as_millis(), 90);
        assert!(Mode::Off.timing(true, NORMAL).is_zero());
    }
}
