//! Toasts, drawn by the app: what the kit draws has no room for a cover, and puts its close button at a
//! fixed spot in the corner. A toast is a line that says what happened and, under it, a quieter one
//! about what. It never grows by itself: what does not fit is cut, and read whole under the pointer.

use crate::widgets::Button;
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::assets::IconName;
use gpui_kit::base::{Root, RootPlugin};
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::GameInput;

use crate::{
    motion,
    theme::{self, TypeScale as _, color},
    widgets::{Glassy as _, ICON_BUTTON, Shape, artwork, frosted, icon_only, star, star_fill},
};

/// How long a toast stays when the pointer is not on it.
const SHOWN_FOR: Duration = Duration::from_secs(5);
/// One that took the user long to earn stays longer.
const TROPHY_SHOWN_FOR: Duration = Duration::from_secs(7);
/// It waits for an answer.
const OFFER_SHOWN_FOR: Duration = Duration::from_secs(12);
/// The same for all, so that several make one column.
const WIDTH: Pixels = px(360.);
/// Of the square of the icon, and of the cover that may take its place.
const TILE: Pixels = px(34.);
const COVER: Pixels = px(38.);
/// Between two covers of a pile, and how many it has at most.
const PILE_STEP: Pixels = px(15.);
const PILE: usize = 3;
/// How far to the right one comes in from.
const SLIDE: f32 = 36.;
const ENTER: Duration = Duration::from_millis(260);
const EXIT: Duration = Duration::from_millis(130);
/// Below the title bar, as gpui-component placed its toasts.
const TOP: Pixels = px(50.);
const MARGIN: Pixels = px(16.);
const MAX_TOASTS: usize = 3;
/// Above every dialog: gpui-component defers its dialogs at 10 and up.
const LAYER_PRIORITY: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Success,
    Trophy,
    Warning,
    Error,
    News,
    /// Something the user may take with its button.
    Offer,
}

/// A button in a toast, such as "Desfazer". Clicking it also dismisses the toast.
type Action = (SharedString, Run);
type Run = Rc<dyn Fn(&mut Window, &mut App)>;

/// What a toast says: what happened, and about what. Only what happened is needed, so a text is one.
#[derive(Clone, Default, PartialEq)]
pub struct Message {
    /// Over the title, in the colour of the toast.
    label: Option<SharedString>,
    title: SharedString,
    detail: Option<SharedString>,
    covers: Vec<Cover>,
    rating: Option<u8>,
}

/// The art of what a toast is about.
#[derive(Clone, PartialEq)]
pub struct Cover {
    pub title: SharedString,
    pub url: Option<String>,
    pub explicit: bool,
    pub shape: Shape,
}

impl Cover {
    pub fn of(game: &GameInput) -> Self {
        Self {
            title: game.title.clone().into(),
            url: game.cover_url.clone(),
            explicit: game.cover_explicit,
            shape: Shape::Portrait,
        }
    }
}

impl Message {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    /// `name`, which is what changed, and `what` happened to it.
    pub fn about(name: impl Into<SharedString>, what: impl Into<SharedString>) -> Self {
        Self::new(what).detail(name)
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into()).filter(|detail: &SharedString| !detail.is_empty());
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn covers(mut self, covers: impl IntoIterator<Item = Cover>) -> Self {
        self.covers = covers.into_iter().take(PILE).collect();
        self
    }

    pub fn rating(mut self, rating: Option<u8>) -> Self {
        self.rating = rating;
        self
    }

    /// A game just finished, with how the user rated it.
    pub fn zerado(game: &GameInput, rating: Option<u8>) -> Self {
        Self::new(game.title.clone())
            .label("Zerado")
            .covers([Cover::of(game)])
            .rating(rating)
    }

    /// What went wrong comes from many places as one text: what comes before its first colon or full
    /// stop is the title, and the rest says more. Never for what names a game, which may have either.
    fn split(mut self) -> Self {
        if self.detail.is_none()
            && let Some(end) = [": ", ". "]
                .iter()
                .filter_map(|mark| self.title.find(mark))
                .min()
        {
            let (title, detail) = (&self.title[..end], &self.title[end + 2..]);
            let (title, detail) = (title.to_owned(), detail.to_owned());
            self.title = title.into();
            self.detail = Some(detail.into());
        }
        self
    }
}

impl From<&'static str> for Message {
    fn from(title: &'static str) -> Self {
        Self::new(title)
    }
}

impl From<String> for Message {
    fn from(title: String) -> Self {
        Self::new(title)
    }
}

impl From<SharedString> for Message {
    fn from(title: SharedString) -> Self {
        Self::new(title)
    }
}

struct Toast {
    id: u64,
    appeared: Instant,
    remaining: Duration,
    resumed: Option<Instant>,
    timeout: Option<Task<()>>,
    repeats: usize,
    height: Rc<std::cell::Cell<Pixels>>,
    closing: Option<Instant>,
    kind: Kind,
    message: Message,
    action: Option<Action>,
    /// What a click anywhere on it does, for one with no button.
    opens: Option<Run>,
}

impl Kind {
    fn shown_for(self) -> Duration {
        match self {
            Self::Trophy => TROPHY_SHOWN_FOR,
            Self::Offer => OFFER_SHOWN_FOR,
            _ => SHOWN_FOR,
        }
    }
}

pub struct Toasts {
    next_id: u64,
    items: Vec<Toast>,
    /// A toast stays while the pointer is on it, so it can be read to the end.
    hovered: Option<u64>,
}

pub fn init(cx: &mut App) {
    Root::register_plugin::<Toasts>(cx, |_, _| Toasts {
        next_id: 0,
        items: Vec::new(),
        hovered: None,
    });
}

pub fn success(message: impl Into<Message>, window: &mut Window, cx: &mut App) {
    show(Kind::Success, message.into(), None, None, window, cx);
}

/// Something was finished: the one toast that celebrates.
pub fn finished(message: impl Into<Message>, window: &mut Window, cx: &mut App) {
    show(Kind::Trophy, message.into(), None, None, window, cx);
}

/// A success that can be taken back, as long as the toast is there.
pub fn success_with_undo(
    message: impl Into<Message>,
    undo: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let action: Action = ("Desfazer".into(), Rc::new(undo));
    show(
        Kind::Success,
        message.into(),
        Some(action),
        None,
        window,
        cx,
    );
}

/// Something found while the user was doing something else, which a click shows.
pub fn news(
    message: impl Into<Message>,
    show_it: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    show(
        Kind::News,
        message.into(),
        None,
        Some(Rc::new(show_it)),
        window,
        cx,
    );
}

/// Something the user may want, taken with the button and forgotten without it.
pub fn offer(
    message: impl Into<Message>,
    label: &'static str,
    take: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let action: Action = (label.into(), Rc::new(take));
    show(Kind::Offer, message.into(), Some(action), None, window, cx);
}

pub fn warning(message: impl Into<Message>, window: &mut Window, cx: &mut App) {
    show(
        Kind::Warning,
        message.into().split(),
        None,
        None,
        window,
        cx,
    );
}

pub fn error(message: impl Into<Message>, window: &mut Window, cx: &mut App) {
    show(Kind::Error, message.into().split(), None, None, window, cx);
}

fn show(
    kind: Kind,
    message: Message,
    action: Option<Action>,
    opens: Option<Run>,
    window: &mut Window,
    cx: &mut App,
) {
    let toasts = window
        .root::<Root>()
        .flatten()
        .and_then(|root| root.read(cx).plugin::<Toasts>());
    if let Some(toasts) = toasts {
        toasts.update(cx, |toasts, cx| {
            toasts.push(kind, message, action, opens, cx)
        });
    }
}

impl Toasts {
    fn push(
        &mut self,
        kind: Kind,
        message: Message,
        action: Option<Action>,
        opens: Option<Run>,
        cx: &mut Context<Self>,
    ) {
        if action.is_none()
            && let Some(item) = self.items.iter_mut().find(|t| {
                t.closing.is_none() && t.action.is_none() && t.kind == kind && t.message == message
            })
        {
            item.repeats += 1;
            item.remaining = kind.shown_for();
            let id = item.id;
            if self.hovered != Some(id) {
                self.resume(id, cx);
            }
            cx.notify();
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(Toast {
            id,
            appeared: Instant::now(),
            closing: None,
            remaining: kind.shown_for(),
            resumed: None,
            timeout: None,
            repeats: 1,
            height: Rc::default(),
            kind,
            message,
            action,
            opens,
        });
        let mut live = self.items.iter().filter(|t| t.closing.is_none());
        if live.clone().count() > MAX_TOASTS
            && let Some(first) = live.next()
        {
            self.dismiss(first.id, cx);
        }
        self.resume(id, cx);
        cx.notify();
    }

    fn resume(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(t) = self
            .items
            .iter_mut()
            .find(|item| item.id == id && item.closing.is_none())
        else {
            return;
        };
        let delay = t.remaining;
        t.resumed = Some(Instant::now());
        t.timeout = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update(cx, |this, cx| this.dismiss(id, cx)).ok();
        }));
    }

    fn hover(&mut self, next: Option<u64>, cx: &mut Context<Self>) {
        if self.hovered == next {
            return;
        }
        if let Some(previous) = self.hovered.take() {
            self.resume(previous, cx);
        }
        if let Some(id) = next
            && let Some(t) = self
                .items
                .iter_mut()
                .find(|t| t.id == id && t.closing.is_none())
        {
            self.hovered = Some(id);
            t.timeout = None;
            if let Some(time) = t.resumed.take() {
                t.remaining = t.remaining.saturating_sub(time.elapsed());
            }
        }
        cx.notify();
    }

    /// An action can only run once, even if clicked again during the fade.
    fn dismiss(&mut self, id: u64, cx: &mut Context<Self>) -> bool {
        let Some(toast) = self
            .items
            .iter_mut()
            .find(|toast| toast.id == id && toast.closing.is_none())
        else {
            return false;
        };
        toast.timeout = None;
        toast.closing = Some(Instant::now());
        if self.hovered == Some(id) {
            self.hovered = None;
        }
        cx.notify();
        true
    }

    fn toast(
        &self,
        toast: &Toast,
        visibility: f32,
        slide: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = toast.id;
        let is_read = self.hovered == Some(id);
        let kind = toast.kind;
        let (icon, tint) = kind.look();
        let tint = color(tint);
        let message = toast.message.clone();
        let art = match message.covers.is_empty() {
            true => icon_tile(icon, tint).into_any_element(),
            false => pile(&message.covers, cx).into_any_element(),
        };
        let art = div()
            .relative()
            .flex_none()
            .child(art)
            .when(kind == Kind::Trophy, |el| el.child(burst(tint)));
        let has_more = message.detail.is_some() || message.rating.is_some();
        let text = v_flex()
            .flex_1()
            .min_w_0()
            .children(message.label.map(|label| {
                div()
                    .truncate()
                    .text_step(theme::LABEL)
                    .font_bold()
                    .text_color(tint)
                    .child(label)
            }))
            .child(
                h_flex()
                    .min_w_0()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            // Alone, it has the room of the line that is not there.
                            .when(!is_read, |el| at_most(el, if has_more { 1 } else { 2 }))
                            .text_step(theme::BODY)
                            .font_semibold()
                            .text_color(color(theme::STRONG))
                            .child(message.title),
                    )
                    .when(toast.repeats > 1, |this| {
                        this.child(
                            div()
                                .flex_none()
                                .text_step(theme::CAPTION)
                                .text_color(color(theme::MUTED))
                                .child(motion::counter(format!("×{}", toast.repeats))),
                        )
                    }),
            )
            .children(message.detail.map(|detail| {
                let lines = if kind.is_problem() { 2 } else { 1 };
                div()
                    .when(!is_read, |el| at_most(el, lines))
                    .text_step(theme::CAPTION)
                    .text_color(color(theme::MUTED))
                    .child(detail)
            }))
            .children(message.rating.map(score));
        let opens = toast.opens.clone();
        let is_celebrated = kind == Kind::Trophy;
        frosted(h_flex())
            .id(("toast", id))
            .flex_none()
            .occlude()
            .relative()
            .left(motion::distance(cx, SLIDE * slide))
            .opacity(visibility)
            .w(WIDTH)
            .items_center()
            .gap_3()
            .py_2p5()
            .pl_3()
            .pr_2p5()
            .rounded(theme::RADIUS_LG)
            .border_color(tint.opacity(0.34))
            .shadow(vec![
                BoxShadow::new(px(0.), px(8.), hsla(0., 0., 0., 0.45)).blur_radius(px(20.)),
                BoxShadow::new(px(0.), px(0.), tint.opacity(0.16)).blur_radius(px(22.)),
            ])
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered {
                    this.hover(Some(id), cx);
                } else if this.hovered == Some(id) {
                    this.hover(None, cx);
                }
            }))
            .when(opens.is_some(), |el| el.cursor_pointer())
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(open) = &opens
                    && this.dismiss(id, cx)
                {
                    open(window, cx);
                }
            }))
            // Its colour falls from the side of the art, so the kind is told before it is read.
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(theme::RADIUS_LG)
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(tint.opacity(0.15), 0.),
                        linear_color_stop(tint.opacity(0.), 0.7),
                    )),
            )
            .when(is_celebrated, |el| {
                el.child(motion::draw(move |w, cx| {
                    let start = *w
                        .use_keyed_state("sweep", cx, |_, _| Instant::now())
                        .read(cx);
                    let t = motion::once(Some(start), Duration::from_millis(1100), w, cx);
                    div()
                        .absolute()
                        .inset_0()
                        .children(t.map(|t| motion::sweep(t, 0.16)))
                }))
            })
            .child(art)
            .child(text)
            .children(toast.action.clone().map(|(label, run)| {
                Button::new(("toast-action", id))
                    .glassy()
                    .small()
                    .flex_none()
                    .label(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        if this.dismiss(id, cx) {
                            run(window, cx);
                        }
                    }))
            }))
            .child(
                // Quiet until the toast is under the pointer: it leaves by itself.
                div()
                    .flex_none()
                    .opacity(if is_read { 1. } else { 0.4 })
                    .child(
                        icon_only(
                            Button::new(("toast-close", id)).glassy().small(),
                            IconName::Close,
                            ICON_BUTTON,
                        )
                        .tooltip("Fechar aviso")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.dismiss(id, cx);
                        })),
                    ),
            )
            // How long there is to take it back. One that asks for nothing needs no clock.
            .when(toast.action.is_some() && !cx.reduce_motion(), |this| {
                let left = toast.left().as_secs_f32() / kind.shown_for().as_secs_f32();
                this.child(
                    div()
                        .absolute()
                        .left(theme::RADIUS_LG)
                        .right(theme::RADIUS_LG)
                        .bottom_0()
                        .h(px(2.))
                        .child(div().h_full().w(relative(left)).bg(tint.opacity(0.6))),
                )
            })
    }
}

impl Toast {
    /// Of its time on screen.
    fn left(&self) -> Duration {
        let gone = self.resumed.map_or(Duration::ZERO, |at| at.elapsed());
        self.remaining.saturating_sub(gone)
    }
}

impl Kind {
    fn look(self) -> (IconName, theme::Tone) {
        match self {
            Self::Success => (IconName::Check, theme::SUCCESS),
            Self::Trophy => (IconName::Trophy, theme::GOLD),
            Self::Warning => (IconName::TriangleAlert, theme::GOLD),
            Self::Error => (IconName::X, theme::DANGER),
            Self::News => (IconName::Bell, theme::SUCCESS),
            Self::Offer => (IconName::ListPlus, theme::ACCENT),
        }
    }

    fn is_problem(self) -> bool {
        matches!(self, Self::Warning | Self::Error)
    }
}

/// Text cut after so many lines, with an ellipsis. One line needs it asked for in its own way.
fn at_most(text: Div, lines: usize) -> Div {
    match lines {
        1 => text.truncate(),
        _ => text.line_clamp(lines).text_ellipsis(),
    }
}

/// The icon of a toast, which lands on its square with a little weight.
fn icon_tile(icon: IconName, tint: Hsla) -> impl IntoElement {
    motion::draw(move |w, cx| {
        let start = *w
            .use_keyed_state("landing", cx, |_, _| Instant::now())
            .read(cx);
        let t = motion::once(Some(start), Duration::from_millis(420), w, cx);
        let scale = t.map_or(1., |t| 0.4 + 0.6 * motion::back(t));
        div()
            .relative()
            .flex_none()
            .size(TILE)
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme::RADIUS)
            .bg(tint.opacity(0.18))
            .child(
                Icon::new(icon)
                    .size(px(17.))
                    .text_color(tint)
                    .transform(Transformation::scale(size(scale, scale))),
            )
    })
}

/// The sparks of what was finished, once the toast is in place.
fn burst(tint: Hsla) -> impl IntoElement {
    motion::draw(move |w, cx| {
        let start = *w
            .use_keyed_state("burst", cx, |_, _| Instant::now())
            .read(cx);
        let t = motion::once(Some(start), Duration::from_millis(1100), w, cx)
            .map(|t| (t - 0.15) / 0.85)
            .filter(|t| *t > 0.);
        div()
            .absolute()
            .inset_0()
            .children(t.map(|t| motion::sparks(t, 52., 18, tint)))
    })
}

/// The covers of a toast, each a little to the right of the one before and behind it.
fn pile(covers: &[Cover], cx: &mut App) -> Div {
    let last = covers.len().saturating_sub(1);
    let height = (covers.iter())
        .map(|cover| cover.shape.height(COVER))
        .fold(px(0.), Pixels::max);
    let edge = color(theme::SURFACE);
    div()
        .relative()
        .flex_none()
        .w(COVER + PILE_STEP * last as f32)
        .h(height)
        // The first is drawn last, over the others.
        .children(covers.iter().enumerate().rev().map(|(index, cover)| {
            let art = artwork(
                &cover.title,
                cover.url.as_deref(),
                cover.explicit,
                cover.shape,
                COVER,
                cx,
            );
            div()
                .absolute()
                .top_0()
                .left(PILE_STEP * index as f32)
                .rounded(theme::RADIUS_SM)
                .shadow(vec![
                    BoxShadow::new(px(0.), px(0.), edge).spread_radius(if last > 0 {
                        px(2.)
                    } else {
                        px(0.)
                    }),
                ])
                .opacity(1. - 0.22 * index as f32)
                .child(art)
        }))
}

/// The stars of what was finished, which light up one after the other.
fn score(rating: u8) -> impl IntoElement {
    motion::draw(move |w, cx| {
        let start = *w
            .use_keyed_state("score", cx, |_, _| Instant::now())
            .read(cx);
        let t = motion::once(Some(start), Duration::from_millis(900), w, cx).unwrap_or(1.);
        // They wait for the toast to be in place.
        let lit = ((t - 0.25) / 0.6).clamp(0., 1.) * 10.;
        h_flex()
            .h(theme::CAPTION.line)
            .gap(px(3.))
            .children((0..5_u8).map(|index| {
                let lit = lit.floor() as u8;
                star(star_fill(index, rating.min(lit)), px(14.))
            }))
    })
}

impl RootPlugin for Toasts {
    fn has_open_layers(&self, _: &App) -> bool {
        !self.items.is_empty()
    }
}

fn visibility(elapsed: Duration, closing: bool) -> f32 {
    let duration = if closing { EXIT } else { ENTER };
    let part = (elapsed.as_secs_f32() / duration.as_secs_f32()).min(1.);
    if closing {
        1. - part.powi(2)
    } else {
        1. - (1. - part).powi(3)
    }
}

impl Render for Toasts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let reduced = cx.reduce_motion();
        let exit = motion::duration(cx, EXIT);
        let enter = motion::duration(cx, ENTER);
        let now = Instant::now();
        self.items
            .retain(|toast| toast.closing.is_none_or(|start| now - start < exit));
        let toasts: Vec<_> = self
            .items
            .iter()
            .map(|toast| {
                let start = toast.closing.unwrap_or(toast.appeared);
                let duration = if toast.closing.is_some() { exit } else { enter };
                let opacity = if duration.is_zero() {
                    1.
                } else {
                    let standard = if toast.closing.is_some() { EXIT } else { ENTER };
                    visibility(
                        standard.mul_f32(
                            ((now - start).as_secs_f32() / duration.as_secs_f32()).min(1.),
                        ),
                        toast.closing.is_some(),
                    )
                };
                // Only one with a clock on it is drawn for as long as it stays.
                let is_timed = toast.action.is_some() && toast.resumed.is_some();
                if opacity < 1. || toast.closing.is_some() || (!reduced && is_timed) {
                    window.request_animation_frame();
                }
                let height = toast.height.clone();
                let measured = height.get();
                let height_now = if measured == px(0.) {
                    0.
                } else {
                    window.with_id(("stack", toast.id), |w| {
                        motion::value("height", measured.into(), motion::NORMAL, w, cx)
                    })
                };
                let progress = if reduced { 1. } else { opacity };
                let slide = match toast.closing {
                    Some(_) => 0.4 * (1. - opacity),
                    None if duration.is_zero() => 0.,
                    None => {
                        let part = (now - start).as_secs_f32() / duration.as_secs_f32();
                        1. - motion::back(part)
                    }
                };
                div()
                    .flex_none()
                    .relative()
                    .mb(px(8.) * progress)
                    .when(measured > px(0.), |el| {
                        el.h(px(height_now.max(1.)) * progress)
                    })
                    .on_children_prepainted(move |items, w, _| {
                        if let Some(child) = items.first()
                            && height.replace(child.size.height) != child.size.height
                        {
                            w.request_animation_frame();
                        }
                    })
                    .child(self.toast(toast, opacity, slide, cx))
            })
            .collect();
        div().size_full().children((!toasts.is_empty()).then(|| {
            deferred(
                v_flex()
                    .absolute()
                    .top(TOP)
                    .right(MARGIN)
                    .w(WIDTH)
                    .items_end()
                    .children(toasts),
            )
            .with_priority(LAYER_PRIORITY)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, ENTER, EXIT, Message, visibility};

    #[test]
    fn what_went_wrong_is_told_before_what_to_do_about_it() {
        let told = |text: &'static str| {
            let message = Message::from(text).split();
            (
                message.title.to_string(),
                message.detail.map(|detail| detail.to_string()),
            )
        };
        assert_eq!(
            told("O acesso venceu. Conecte de novo."),
            ("O acesso venceu".into(), Some("Conecte de novo.".into()))
        );
        assert_eq!(
            told("Não foi possível salvar: disco cheio. Libere espaço."),
            (
                "Não foi possível salvar".into(),
                Some("disco cheio. Libere espaço.".into())
            )
        );
        assert_eq!(told("Sem conexão."), ("Sem conexão.".into(), None));
    }

    #[test]
    fn toast_fades_in_and_out_once() {
        assert_eq!(visibility(Duration::ZERO, false), 0.);
        assert_eq!(visibility(ENTER * 2, false), 1.);
        assert_eq!(visibility(Duration::ZERO, true), 1.);
        assert_eq!(visibility(EXIT * 2, true), 0.);
        assert!(visibility(ENTER / 2, false) > visibility(ENTER / 4, false));
        assert!(visibility(EXIT / 2, true) < visibility(EXIT / 4, true));
    }
}
