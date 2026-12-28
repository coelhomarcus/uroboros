//! How the page of an anime, a manga or a comic is laid out, as AniList lays out its own: a low banner, the
//! cover over its lower edge with what is done with it under it, the name and the synopsis beside
//! the cover, and under them a narrow column of what it is beside a wide one of what the user made
//! of it. Neither has a logo, so the cover leads.

use std::sync::Arc;

use gpui_kit::component::{h_flex, scroll::ScrollableElement as _, v_flex};
use gpui_kit::{prelude::*, *};

use uroboros_shared::GalleryOwner;

use crate::{
    grow::grow,
    images::{Cache, ImageSize, Picture},
    shell::page_width,
    theme::{self, TypeScale as _, color},
    views::{captures, tiles::PAGE_PADDING, translation::Readable},
    widgets::{
        Button, Glassy as _, aspect_ratio, no_art, panel, placeholder, section_row, section_title,
        texel, whole_poster,
    },
};

/// Past this the lines of text are too long to follow. Only the banner goes on to the edges.
const MAX_PAGE: Pixels = px(1200.);
/// From this width of the page on, the cover stands beside the name, and what it is beside what the
/// user made of it.
const WIDE_PAGE: Pixels = px(860.);
const COVER: Pixels = px(230.);
/// How far the cover goes up over the banner.
const OVER_BANNER: Pixels = px(150.);
const BANNER_SHARE: f32 = 0.32;
const BANNER_MIN: Pixels = px(200.);
const BANNER_MAX: Pixels = px(330.);
const COLUMN_GAP: Pixels = px(32.);
/// Under each section of the wide column.
pub const SECTION_GAP: Pixels = px(32.);
/// A synopsis longer than this many lines shows that many, until the user asks for the rest.
const SYNOPSIS_LINES: usize = 7;

/// What a page fills in.
pub struct Parts {
    /// Tells the page of one from that of another, for its scroll and what it keeps.
    pub key: String,
    /// Whose images the page shows and takes.
    pub owner: GalleryOwner,
    pub title: String,
    /// The romaji, else the native one, under the title.
    pub other_title: Option<String>,
    pub banner_url: Option<String>,
    pub cover_url: Option<String>,
    pub cover_explicit: bool,
    /// Under the cover: its shelf and the button that records it seen.
    pub actions: Div,
    /// Under them: how far the user is, where that is counted.
    pub progress: Option<Div>,
    pub gear: AnyElement,
    pub synopsis: Readable,
    /// The narrow column: what it is.
    pub side: Vec<Div>,
    /// The wide column: what the user made of it.
    pub main: Vec<Div>,
}

/// Width of the column that says what the user made of it.
pub fn main_width(window: &Window) -> Pixels {
    let page = page_width(window);
    let inner = page.min(MAX_PAGE) - PAGE_PADDING * 2.;
    match page >= WIDE_PAGE {
        true => inner - COVER - COLUMN_GAP,
        false => inner,
    }
}

pub fn layout(parts: Parts, window: &mut Window, cx: &mut App) -> AnyElement {
    let page = page_width(window);
    let is_wide = page >= WIDE_PAGE;
    let scroll = window.use_keyed_state(
        SharedString::from(format!("{}-scroll", parts.key)),
        cx,
        |_, _| ScrollHandle::default(),
    );
    let scroll = scroll.read(cx).clone();
    let banner_height = banner_height(window);
    let banner = banner(&parts, page, banner_height, cx);
    let cover = whole_poster(
        &parts.title,
        parts.cover_url.as_deref(),
        parts.cover_explicit,
        COVER,
        window,
        cx,
    )
    .flex_none()
    .shadow(vec![
        BoxShadow::new(px(0.), px(8.), color(theme::BACKGROUND).opacity(0.6)).blur_radius(px(24.)),
    ]);
    let left = v_flex()
        .flex_none()
        .w(COVER)
        .gap_3()
        .child(cover)
        .child(parts.actions.w_full())
        .children(parts.progress.map(|progress| panel().p_3().child(progress)));
    let names = v_flex()
        .gap_1()
        .child(
            h_flex()
                .items_start()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_step(theme::HEADING)
                        .font_weight(FontWeight::BOLD)
                        .text_color(color(theme::STRONG))
                        .child(parts.title.clone()),
                )
                .child(div().flex_none().child(parts.gear)),
        )
        .children(parts.other_title.map(|other| {
            div()
                .text_step(theme::BODY)
                .text_color(color(theme::MUTED))
                .child(other)
        }));
    let about = v_flex()
        .flex_1()
        .min_w_0()
        .gap_4()
        .child(names)
        .child(synopsis(&parts.key, parts.synopsis, window, cx));
    let side = v_flex().flex_none().gap_4().children(parts.side);
    // The images the user added come under what they wrote. They ease in when the first is added.
    let owner = parts.owner;
    let images = captures::section(owner, main_width(window), cx);
    let images = grow(
        SharedString::from(format!("{}-captures", parts.key)),
        div().children(images.map(|images| images.pb(SECTION_GAP))),
        window,
        cx,
    );
    let main = v_flex()
        .flex_1()
        .min_w_0()
        .children(parts.main)
        .child(images);
    let left = div().flex_none().mt(-OVER_BANNER).child(left);
    // Wide, the cover goes up over the banner and the name stands beside it, under the banner. Each
    // column goes on by itself, so that a short synopsis leaves no hole beside what is under the
    // cover.
    let body = match is_wide {
        true => h_flex()
            .items_start()
            .gap(COLUMN_GAP)
            .child(
                v_flex()
                    .flex_none()
                    .gap_6()
                    .child(left)
                    .child(side.w(COVER)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_8()
                    .child(about.flex_none().pt_6())
                    .child(main.flex_none()),
            ),
        false => v_flex()
            .gap_6()
            .child(left)
            .child(about.flex_none())
            .child(main.flex_none())
            .child(side),
    };
    let centered = || {
        div()
            .relative()
            .w_full()
            .max_w(MAX_PAGE)
            .mx_auto()
            .px(PAGE_PADDING)
    };
    div()
        .relative()
        .size_full()
        // Images dropped on the page go into its gallery, as on that of a game.
        .on_drop(move |dropped: &ExternalPaths, window, cx| {
            captures::add(owner, dropped.paths().to_vec(), window, cx);
        })
        .child(
            div()
                .id(SharedString::from(format!("{}-page", parts.key)))
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .child(v_flex().child(banner).child(centered().pb_16().child(body))),
        )
        .vertical_scrollbar(&scroll)
        .into_any_element()
}

/// Only the window decides it, so the page never moves when the image arrives.
fn banner_height(window: &Window) -> Pixels {
    (window.viewport_size().height * BANNER_SHARE)
        .clamp(BANNER_MIN, BANNER_MAX)
        .round()
}

enum Backdrop {
    Loading,
    Image(Arc<RenderImage>),
    None,
}

/// The banner of the site it came from, else the cover blurred into colour: even an explicit cover
/// the user keeps hidden is only colour then.
fn backdrop(parts: &Parts, cx: &mut App) -> Backdrop {
    if let Some(url) = parts.banner_url.as_deref() {
        match Cache::Banners.picture(url, ImageSize::Hero, cx) {
            Picture::Ready(image) => return Backdrop::Image(image),
            Picture::Loading => return Backdrop::Loading,
            Picture::Missing => {}
        }
    }
    let blurred =
        (parts.cover_url.as_deref()).map(|url| Cache::Covers.picture(url, ImageSize::Blur, cx));
    match blurred {
        Some(Picture::Ready(image)) => Backdrop::Image(image),
        Some(Picture::Loading) => Backdrop::Loading,
        Some(Picture::Missing) | None => Backdrop::None,
    }
}

fn banner(parts: &Parts, width: Pixels, height: Pixels, cx: &mut App) -> Div {
    let frame = div()
        .relative()
        .flex_none()
        .w_full()
        .h(height)
        .overflow_hidden()
        .bg(no_art());
    let image = match backdrop(parts, cx) {
        Backdrop::Image(image) => image,
        Backdrop::Loading => {
            return frame.child(
                placeholder()
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded_none(),
            );
        }
        Backdrop::None => return frame,
    };
    // As wide as the page, cut at the top and bottom: faces are mostly in the upper part.
    let drawn = (width / aspect_ratio(&image)).max(height);
    let top = ((height - drawn) * 0.35).min(px(0.));
    let edge = texel(&image, width);
    let shade = color(theme::BACKGROUND);
    frame
        .child(
            img(image)
                .absolute()
                .left(-edge)
                .top(top)
                .w(width + edge * 2.)
                .h(drawn)
                .object_fit(ObjectFit::Cover),
        )
        // Into the page at its foot, where the cover stands over it.
        .child(div().absolute().inset_0().bg(linear_gradient(
            180.,
            linear_color_stop(shade.opacity(0.), 0.45),
            linear_color_stop(shade.opacity(0.95), 1.),
        )))
}

/// The synopsis, cut after a few lines when long, with the way to the rest and to the other language.
fn synopsis(key: &str, synopsis: Readable, window: &mut Window, cx: &mut App) -> Div {
    let open = window.use_keyed_state(
        SharedString::from(format!("{key}-synopsis-open")),
        cx,
        |_, _| false,
    );
    let is_open = *open.read(cx);
    let Readable { text, switch, note } = synopsis;
    // Lines that a paragraph wraps into are not known before it is laid out: the count of breaks
    // and of characters says when it is surely long.
    let is_long = text.lines().count() > SYNOPSIS_LINES / 2 || text.chars().count() > 600;
    let paragraph = div()
        .text_step(theme::BODY)
        .text_color(color(theme::TEXT))
        .whitespace_normal()
        .when(is_long && !is_open, |this| {
            this.line_clamp(SYNOPSIS_LINES).text_ellipsis()
        })
        .child(text);
    v_flex()
        .items_start()
        .gap_2()
        .child(section_row(section_title("Sinopse"), switch).w_full())
        .child(paragraph)
        .children(note)
        .when(is_long, |this| {
            this.child(
                Button::new(SharedString::from(format!("{key}-synopsis-more")))
                    .glassy()
                    .label(if is_open { "Ler menos" } else { "Ler mais" })
                    .on_click(move |_, _, cx| {
                        open.update(cx, |open, cx| {
                            *open = !*open;
                            cx.notify();
                        })
                    }),
            )
        })
}

/// In place of the count, for one seen to its end and on no shelf now: that it was, all of it, when
/// and how many times. Seeing it again is the one thing left to do, so the page offers only that.
pub fn done_panel(
    label: &'static str,
    all: Option<String>,
    last: Option<chrono::NaiveDate>,
    times: usize,
) -> Div {
    let line = |text: String| {
        div()
            .text_step(theme::CAPTION)
            .text_color(color(theme::MUTED))
            .child(text)
    };
    v_flex()
        .gap_1()
        .child(
            h_flex()
                .gap_2()
                .child(
                    gpui_kit::component::Icon::new(gpui_kit::assets::IconName::CircleCheck)
                        .size_4()
                        .text_color(color(theme::SUCCESS)),
                )
                .child(
                    div()
                        .text_step(theme::BODY)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(theme::STRONG))
                        .child(label),
                ),
        )
        .children(all.map(line))
        .children(last.map(|on| line(format!("Em {}", crate::format::date(on)))))
        .children((times > 1).then(|| line(format!("{times} vezes"))))
}

/// One line of what it is, as AniList writes them: the name over the value.
pub fn fact(label: &'static str, value: String) -> Div {
    v_flex()
        .gap_0p5()
        .child(
            div()
                .text_step(theme::LABEL)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(theme::MUTED))
                .child(label),
        )
        .child(
            div()
                .text_step(theme::CAPTION)
                .text_color(color(theme::TEXT))
                .child(value),
        )
}
