//! Colours and typography.
//!
//! A theme is a [`Palette`]. The screens name a colour by what it is for, and [`color`] reads it from
//! the theme in use, so that changing the theme repaints everything without touching a screen.

use std::{
    borrow::Cow,
    cell::Cell,
    time::{Duration, Instant},
};

use gpui_kit::base::{ScrollbarStyles, Theme as BaseTheme};
use gpui_kit::component::{Theme, ThemeMode, ThemeToken};
use gpui_kit::{App, BoxShadow, Hsla, Pixels, Point, Styled, hsla, px, rgb};
use uroboros_shared::GameStatus;

use crate::{config::Scheme, nav::MediaShelf, widgets::tinted};

/// The colours a theme decides. The others mean the same in all of them.
#[derive(Clone, Copy)]
struct Palette {
    background: u32,
    /// The bar at the left, barely apart from the page.
    sidebar: u32,
    surface: u32,
    raised: u32,
    border: u32,
    text: u32,
    strong: u32,
    muted: u32,
    primary: u32,
    /// How much of `primary` its glass takes at the top: the lighter it is, the less, or the text
    /// over it could not be read.
    glow: f32,
    /// How much of `accent` the edge of that glass takes: white shines far more than a colour.
    edge: f32,
    accent: u32,
    no_art: u32,
    danger: u32,
    success: u32,
    /// Behind a dialog, over the page.
    overlay: u32,
    shelves: Shelves,
}

/// The colours that tell the shelves apart. One of those abandoned is in the colour of danger.
#[derive(Clone, Copy)]
struct Shelves {
    /// None: that of success.
    playing: Option<u32>,
    ongoing: u32,
    backlog: u32,
    wishlist: u32,
    paused: u32,
}

/// Those of every theme that does not come with its own.
const SHELVES: Shelves = Shelves {
    playing: None,
    ongoing: 0x9d8cf2,
    backlog: 0x74a9ea,
    wishlist: 0xe9b65c,
    paused: 0xa39aa5,
};

/// Graphite with cool gray panels. White is the only accent, so the art of the games is what has
/// colour.
const CARBON: Palette = Palette {
    background: 0x101014,
    sidebar: 0x141418,
    surface: 0x18181c,
    raised: 0x222228,
    border: 0x2c2c32,
    text: 0xd9d9dd,
    strong: 0xffffff,
    muted: 0x9a9a9a,
    primary: 0xffffff,
    glow: 0.3,
    edge: 0.18,
    accent: 0xffffff,
    no_art: 0x36363d,
    danger: 0xe5484d,
    success: 0x2fb36d,
    overlay: 0x08080a,
    shelves: SHELVES,
};

/// "Purple Freedom" on "Beyond Black": every surface is the black lifted towards the purple, so
/// nothing looks plain gray next to it.
const PURPLE: Palette = Palette {
    background: 0x060305,
    sidebar: 0x0b070b,
    surface: 0x110b11,
    raised: 0x1c141c,
    border: 0x2a1f2b,
    text: 0xd2d2d2,
    strong: 0xf5f1f5,
    muted: 0x958b96,
    primary: 0xa051a2,
    glow: 0.75,
    edge: 0.5,
    accent: 0xcb82cd,
    no_art: 0x3a1f3d,
    danger: 0xe0695c,
    success: 0x63cf95,
    overlay: 0x030103,
    shelves: SHELVES,
};

/// Deep navy under a clear blue.
const MIDNIGHT: Palette = Palette {
    background: 0x0a0e18,
    sidebar: 0x0d1220,
    surface: 0x121828,
    raised: 0x1c2438,
    border: 0x2a3450,
    text: 0xd3d9e6,
    strong: 0xf4f7ff,
    muted: 0x8d98b0,
    primary: 0x3b6fe0,
    glow: 0.7,
    edge: 0.5,
    accent: 0x7aa5ff,
    no_art: 0x24365f,
    danger: 0xe5565b,
    success: 0x3fbf86,
    overlay: 0x05070d,
    shelves: SHELVES,
};

/// The bottom of the sea, lit in teal.
const OCEAN: Palette = Palette {
    background: 0x061013,
    sidebar: 0x08151a,
    surface: 0x0c1c22,
    raised: 0x142a32,
    border: 0x1f3d47,
    text: 0xcfdde0,
    strong: 0xeefbfd,
    muted: 0x84a0a7,
    primary: 0x17889a,
    glow: 0.7,
    edge: 0.5,
    accent: 0x5fd6e4,
    no_art: 0x14434e,
    danger: 0xe5605f,
    success: 0x45c98f,
    overlay: 0x030809,
    shelves: SHELVES,
};

/// The green of a console light on almost black.
const EMERALD: Palette = Palette {
    background: 0x08100c,
    sidebar: 0x0b1510,
    surface: 0x101c16,
    raised: 0x182a21,
    border: 0x243d30,
    text: 0xd0ddd5,
    strong: 0xf0fbf5,
    muted: 0x87a094,
    primary: 0x1b8f57,
    glow: 0.7,
    edge: 0.5,
    accent: 0x58d99a,
    no_art: 0x1a4530,
    danger: 0xe5605a,
    success: 0x4fd08e,
    overlay: 0x040806,
    shelves: SHELVES,
};

/// Embers: red over black that leans to it.
const CRIMSON: Palette = Palette {
    background: 0x0f0809,
    sidebar: 0x140b0c,
    surface: 0x1b0f11,
    raised: 0x29171a,
    border: 0x3d2226,
    text: 0xdfd2d3,
    strong: 0xfff3f3,
    muted: 0xa58d8f,
    primary: 0xc8323f,
    glow: 0.7,
    edge: 0.5,
    accent: 0xff7a80,
    no_art: 0x4a1b21,
    danger: 0xe0683a,
    success: 0x4fc48a,
    overlay: 0x070304,
    shelves: SHELVES,
};

/// An old terminal: amber on warm black.
const AMBER: Palette = Palette {
    background: 0x100c07,
    sidebar: 0x15100a,
    surface: 0x1c160e,
    raised: 0x2a2116,
    border: 0x3f3120,
    text: 0xe0d7c8,
    strong: 0xfff8ec,
    muted: 0xa39680,
    primary: 0xc26f16,
    glow: 0.55,
    edge: 0.5,
    accent: 0xffb454,
    no_art: 0x4a3314,
    danger: 0xe5574f,
    success: 0x63c284,
    overlay: 0x070503,
    shelves: SHELVES,
};

/// The site of Backloggd, in the colours its own style sheet names: slate panels on graphite, its pink
/// for what leads, and a colour for each shelf.
const BACKLOGGD: Palette = Palette {
    background: 0x16181c,
    sidebar: 0x1b1e24,
    surface: 0x242832,
    raised: 0x30394c,
    border: 0x3b414e,
    text: 0xcbd4dc,
    strong: 0xffffff,
    muted: 0x8f9ca7,
    primary: 0xea377a,
    glow: 0.7,
    edge: 0.5,
    accent: 0xfc6399,
    no_art: 0x3f4b64,
    danger: 0xea4747,
    success: 0x43b94f,
    overlay: 0x0b0c0f,
    shelves: Shelves {
        playing: Some(0x856fef),
        ongoing: 0x839df9,
        backlog: 0xefe36f,
        wishlist: 0x70a9c8,
        paused: 0xe69b3e,
    },
};

/// Cherry blossom at night.
const SAKURA: Palette = Palette {
    background: 0x110a0e,
    sidebar: 0x160e13,
    surface: 0x1e131a,
    raised: 0x2c1d27,
    border: 0x422b3a,
    text: 0xe2d5dc,
    strong: 0xfff4f9,
    muted: 0xa9919d,
    primary: 0xc64a80,
    glow: 0.65,
    edge: 0.5,
    accent: 0xff9cc2,
    no_art: 0x4f2439,
    danger: 0xe8605a,
    success: 0x5fc997,
    overlay: 0x080406,
    shelves: SHELVES,
};

/// An arcade at night: magenta glass with edges of cyan.
const NEON: Palette = Palette {
    background: 0x0b0714,
    sidebar: 0x0f0a1b,
    surface: 0x150e24,
    raised: 0x211739,
    border: 0x34245a,
    text: 0xd9d3ea,
    strong: 0xf8f4ff,
    muted: 0x988db5,
    primary: 0xc22aa8,
    glow: 0.65,
    edge: 0.6,
    accent: 0x3fe0ec,
    no_art: 0x3b1f66,
    danger: 0xff5470,
    success: 0x3fdc97,
    overlay: 0x050309,
    shelves: SHELVES,
};

/// The four greens of a handheld of 1989.
const HANDHELD: Palette = Palette {
    background: 0x0e120a,
    sidebar: 0x12170d,
    surface: 0x181e11,
    raised: 0x242c19,
    border: 0x364225,
    text: 0xd3dcb4,
    strong: 0xf0f7d2,
    muted: 0x95a274,
    primary: 0x74902a,
    glow: 0.6,
    edge: 0.5,
    accent: 0xb6d353,
    no_art: 0x3a4a1c,
    danger: 0xdc6a4a,
    success: 0x8fc64a,
    overlay: 0x070905,
    shelves: SHELVES,
};

/// Slate and ice, the lightest of the dark ones.
const ARCTIC: Palette = Palette {
    background: 0x1b202a,
    sidebar: 0x1f2530,
    surface: 0x242b37,
    raised: 0x2f3846,
    border: 0x3f4a5c,
    text: 0xd8dee9,
    strong: 0xf5f8fc,
    muted: 0xa3afc2,
    primary: 0x4a80ad,
    glow: 0.6,
    edge: 0.5,
    accent: 0x8fcbdc,
    no_art: 0x3d4c60,
    danger: 0xd9616b,
    success: 0x86c08b,
    overlay: 0x0e1117,
    shelves: SHELVES,
};

/// Black that an OLED screen turns off, with white as the only accent.
const OLED: Palette = Palette {
    background: 0x000000,
    sidebar: 0x050505,
    surface: 0x0a0a0a,
    raised: 0x171717,
    border: 0x262626,
    text: 0xd6d6d6,
    strong: 0xffffff,
    muted: 0x929292,
    primary: 0xffffff,
    glow: 0.26,
    edge: 0.18,
    accent: 0xffffff,
    no_art: 0x2a2a2a,
    danger: 0xe5484d,
    success: 0x2fb36d,
    overlay: 0x000000,
    shelves: SHELVES,
};

impl Palette {
    fn playing(&self) -> u32 {
        self.shelves.playing.unwrap_or(self.success)
    }
}

fn palette_of(scheme: Scheme) -> &'static Palette {
    match scheme {
        Scheme::Carbon => &CARBON,
        Scheme::Purple => &PURPLE,
        Scheme::Midnight => &MIDNIGHT,
        Scheme::Ocean => &OCEAN,
        Scheme::Emerald => &EMERALD,
        Scheme::Crimson => &CRIMSON,
        Scheme::Amber => &AMBER,
        Scheme::Backloggd => &BACKLOGGD,
        Scheme::Sakura => &SAKURA,
        Scheme::Neon => &NEON,
        Scheme::Handheld => &HANDHELD,
        Scheme::Arctic => &ARCTIC,
        Scheme::Oled => &OLED,
    }
}

thread_local! {
    static CURRENT: Cell<Palette> = Cell::new(*palette_of(Scheme::default()));
    static GENERATION: Cell<u64> = const { Cell::new(0) };
    static WAVE: Cell<Option<Wave>> = const { Cell::new(None) };
    static PAGE_TINT: Cell<Option<(u32, f32)>> = const { Cell::new(None) };
}

/// How much of the colour of the art the light of glass takes on the page of a game, at most: enough
/// to tell one game from another, never so much that the theme is lost.
const ART_TINT_MOST: f32 = 0.5;

/// The glass built while this lives takes a little of a colour, that of the art of the page being
/// drawn, an amount of the way in (from 0 to 1, as it eases in). Dropped, glass is plain again.
pub struct ArtTint(Option<(u32, f32)>);

impl ArtTint {
    pub fn enter(tint: Option<(u32, f32)>) -> Self {
        let tint = tint.map(|(colour, amount)| (colour, amount.clamp(0., 1.) * ART_TINT_MOST));
        Self(PAGE_TINT.replace(tint))
    }
}

impl Drop for ArtTint {
    fn drop(&mut self) {
        PAGE_TINT.set(self.0);
    }
}

/// The light glass is made of: the strongest text colour, with a little of the colour of the art of
/// the page in sight, if any.
pub fn glass_light() -> Hsla {
    let strong = palette().strong;
    let light = match PAGE_TINT.get() {
        Some((colour, amount)) => blend_hex(strong, colour, amount),
        None => strong,
    };
    rgb(light).into()
}

/// The new theme spreading from where it was chosen, while the colours change under it.
#[derive(Clone, Copy)]
struct Wave {
    origin: Point<Pixels>,
    start: Instant,
    length: Duration,
    to: Palette,
}

/// A wave as it is in this frame: its centre, how far it went (from 0 to 1), and its colours.
pub struct WaveFrame {
    pub origin: Point<Pixels>,
    pub progress: f32,
    pub fill: Hsla,
    pub ring: Hsla,
}

fn palette() -> Palette {
    CURRENT.get()
}

/// `to` over `from`, `amount` of it.
pub fn blend_hex(from: u32, to: u32, amount: f32) -> u32 {
    let channel = |n: u32| {
        let (a, b) = (((from >> n) & 255) as f32, ((to >> n) & 255) as f32);
        (a + (b - a) * amount).round() as u32
    };
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

fn mix(from: Palette, to: Palette, amount: f32) -> Palette {
    let lerp = |a: f32, b: f32| a + (b - a) * amount;
    let blend = |a: u32, b: u32| blend_hex(a, b, amount);
    Palette {
        background: blend(from.background, to.background),
        sidebar: blend(from.sidebar, to.sidebar),
        surface: blend(from.surface, to.surface),
        raised: blend(from.raised, to.raised),
        border: blend(from.border, to.border),
        text: blend(from.text, to.text),
        strong: blend(from.strong, to.strong),
        muted: blend(from.muted, to.muted),
        primary: blend(from.primary, to.primary),
        accent: blend(from.accent, to.accent),
        no_art: blend(from.no_art, to.no_art),
        danger: blend(from.danger, to.danger),
        success: blend(from.success, to.success),
        overlay: blend(from.overlay, to.overlay),
        shelves: Shelves {
            playing: Some(blend(from.playing(), to.playing())),
            ongoing: blend(from.shelves.ongoing, to.shelves.ongoing),
            backlog: blend(from.shelves.backlog, to.shelves.backlog),
            wishlist: blend(from.shelves.wishlist, to.shelves.wishlist),
            paused: blend(from.shelves.paused, to.shelves.paused),
        },

        glow: lerp(from.glow, to.glow),
        edge: lerp(from.edge, to.edge),
    }
}

/// Changes the theme in a wave of its colour that spreads from `origin`, where it was chosen. With
/// motion reduced the colours only fade, and with motion off they change at once.
pub fn transition(
    scheme: Scheme,
    origin: Point<Pixels>,
    window: &mut gpui_kit::Window,
    cx: &mut App,
) {
    let generation = GENERATION.get().wrapping_add(1);
    GENERATION.set(generation);
    let to = *palette_of(scheme);
    let start = Instant::now();
    let length = crate::motion::duration(cx, crate::motion::WAVE);
    WAVE.set((!cx.reduce_motion() && !length.is_zero()).then_some(Wave {
        origin,
        start,
        length,
        to,
    }));
    animate(generation, palette(), to, start, window, cx);
}

/// The wave of the theme just chosen, while it spreads.
pub fn wave() -> Option<WaveFrame> {
    let wave = WAVE.get()?;
    let progress = wave.start.elapsed().as_secs_f32() / wave.length.as_secs_f32();
    if progress >= 1. {
        WAVE.set(None);
        return None;
    }
    let tint: Hsla = rgb(wave.to.primary).into();
    let edge: Hsla = rgb(wave.to.accent).into();
    // Strong at first, gone by the time it reaches the far corner, so it never lingers over the page.
    let fade = 1. - progress;
    Some(WaveFrame {
        origin: wave.origin,
        progress: crate::motion::ease(progress),
        fill: tint.opacity(wave.to.glow * 0.3 * fade),
        ring: edge.opacity(wave.to.edge * 1.6 * fade),
    })
}

fn animate(
    generation: u64,
    from: Palette,
    to: Palette,
    start: Instant,
    window: &mut gpui_kit::Window,
    cx: &mut App,
) {
    if generation != GENERATION.get() {
        return;
    }
    // The colours change as long as the wave takes to cross the window, or briefly without one.
    let length = match WAVE.get() {
        Some(wave) => wave.length,
        None => crate::motion::duration(cx, crate::motion::MEDIUM),
    };
    let elapsed = start.elapsed();
    if elapsed >= length {
        CURRENT.set(to);
    } else {
        CURRENT.set(mix(
            from,
            to,
            crate::motion::ease(elapsed.as_secs_f32() / length.as_secs_f32()),
        ));
        window.on_next_frame(move |window, cx| animate(generation, from, to, start, window, cx));
    }
    paint(cx);
}

/// A colour by what it is for, whichever theme is in use.
#[derive(Clone, Copy)]
pub struct Tone(fn(&Palette) -> u32);

pub const OVERLAY: Tone = Tone(|p| p.overlay);
pub const BACKGROUND: Tone = Tone(|p| p.background);
pub const SIDEBAR: Tone = Tone(|p| p.sidebar);
pub const SURFACE: Tone = Tone(|p| p.surface);
pub const RAISED: Tone = Tone(|p| p.raised);
pub const BORDER: Tone = Tone(|p| p.border);
pub const TEXT: Tone = Tone(|p| p.text);
/// Titles and numbers that lead a screen.
pub const STRONG: Tone = Tone(|p| p.strong);
pub const MUTED: Tone = Tone(|p| p.muted);
pub const PRIMARY: Tone = Tone(|p| p.primary);
/// Text and icons over [`PRIMARY`].
/// The primary colour, light enough for small text, icons and stars on the background.
pub const ACCENT: Tone = Tone(|p| p.accent);
/// Lit end of the gradient that stands in for missing art.
pub const NO_ART: Tone = Tone(|p| p.no_art);
pub const DANGER: Tone = Tone(|p| p.danger);
pub const SUCCESS: Tone = Tone(|p| p.success);
// PlayStation trophy grades, in the metals players know them by.
pub const BRONZE: Tone = Tone(|_| 0xc4834f);
pub const SILVER: Tone = Tone(|_| 0xb9c0c9);
pub const GOLD: Tone = Tone(|_| 0xe2b33c);
pub const PLATINUM: Tone = Tone(|_| 0x9fc3e6);

// Corners, from small marks to floating cards. Spacing comes from the steps of GPUI itself
// (`gap_2`, `p_3`…), so only what those do not cover is here.
pub const RADIUS_XS: Pixels = px(4.);
/// Chips, skeletons and small covers.
pub const RADIUS_SM: Pixels = px(6.);
/// Covers, buttons and inputs.
pub const RADIUS: Pixels = px(8.);
/// Panels inside a dialog.
pub const RADIUS_LG: Pixels = px(12.);
/// Cards and toasts.
pub const RADIUS_XL: Pixels = px(14.);

/// Height of every control: buttons, inputs, choices and paths. It is the height the kit gives its own
/// at our root size, so that ours line up with them.
pub const CONTROL_HEIGHT: Pixels = px(28.);
/// Of what is inside a control, such as one of several choices.
pub const CONTROL_HEIGHT_SM: Pixels = px(22.);
/// Height of the action a page leads with, such as the shelf of a game, as tall as Steam has it.
pub const ACTION_HEIGHT: Pixels = px(44.);
/// The kit adds its search box above eight rows of 27px and two 4px insets.
pub const SELECT_LIST_HEIGHT: Pixels = px(224.);
/// Eight menu rows plus a divider, padding and border.
pub const MENU_MAX_HEIGHT: Pixels = px(258.);
/// Of a menu that is read, as that of the notices.
pub const MENU_TALL_HEIGHT: Pixels = px(480.);
pub const MENU_ROW: Pixels = px(30.);
/// A line with a second one under its name, tall enough for a cover beside them.
pub const MENU_DETAILED_ROW: Pixels = px(52.);
/// Width of a divider line.
pub const HAIRLINE: Pixels = px(1.);

/// Widths of the dialogs: a short list to choose from, a form, and a grid of results or images.
/// Galleries take what the window gives them instead.
pub const DIALOG_SM: Pixels = px(600.);
pub const DIALOG_MD: Pixels = px(760.);
pub const DIALOG_LG: Pixels = px(860.);
/// What a dialog takes around its content: padding and border.
pub const DIALOG_FRAME: Pixels = px(34.);
/// What a dialog with a title takes from the height of the window: its margins, padding and title.
pub const DIALOG_CHROME: Pixels = px(100.);
/// What a row of buttons at its foot adds to that.
pub const DIALOG_FOOTER: Pixels = px(48.);
/// The strip at the right of whatever scrolls, where its bar shows. What scrolls keeps it free, so the
/// bar never lies over a line.
pub const SCROLL_GUTTER: Pixels = px(10.);
/// The bar itself: thin, and a little wider under the pointer.
const SCROLL_THUMB: Pixels = px(4.);
const SCROLL_THUMB_HOVER: Pixels = px(6.);

/// A step of the type scale. Every text takes one, by what it is to the text around it, so that
/// the same thing reads the same on every screen:
///
/// - [`DISPLAY`] and [`HEADING`]: the name of a page and its big figures.
/// - [`SUBHEADING`]: the title of a dialog. [`SECTION`]: the title of a section of a page.
/// - [`LEAD`]: the one figure of a card, such as a price.
/// - [`BODY`]: running text, the name of a line in a list, buttons and fields. The size of the root.
/// - [`CAPTION`]: what says more about a name: details, dates, a description, a note.
/// - [`LABEL`]: the smallest that is read: the label of a field or of a card, tags, counts.
///
/// Titles and names are semibold; the name of a page and figures are bold. GPUI's own steps (`text_xs` and the rest) are
/// not used: they follow the root size into fractions of a pixel.
#[derive(Debug, Clone, Copy)]
pub struct TextStep {
    pub size: Pixels,
    pub line: Pixels,
}

/// The title of a game and the big numbers of the statistics.
pub const DISPLAY: TextStep = TextStep {
    size: px(38.),
    line: px(44.),
};
/// Big figures inside a form or an empty screen.
pub const HEADING: TextStep = TextStep {
    size: px(30.),
    line: px(36.),
};
/// The title of a dialog.
pub const SUBHEADING: TextStep = TextStep {
    size: px(20.),
    line: px(28.),
};
/// The title of a section of a page.
pub const SECTION: TextStep = TextStep {
    size: px(18.),
    line: px(24.),
};
/// The figure a card is about.
pub const LEAD: TextStep = TextStep {
    size: px(16.),
    line: px(22.),
};
/// The lines of a menu, read at a glance.
pub const MENU: TextStep = TextStep {
    size: px(14.),
    line: px(20.),
};
/// Running text and names. The root size of the app, at the line GPUI gives it.
pub const BODY: TextStep = TextStep {
    size: px(14.),
    line: px(22.),
};
/// What says more about a name.
pub const CAPTION: TextStep = TextStep {
    size: px(13.),
    line: px(20.),
};
/// Labels, tags and counts.
pub const LABEL: TextStep = TextStep {
    size: px(12.),
    line: px(16.),
};
pub trait TypeScale: Styled + Sized {
    fn text_step(self, step: TextStep) -> Self {
        self.text_size(step.size).line_height(step.line)
    }
}

impl<T: Styled> TypeScale for T {}

const FONT: &str = "Figtree";
const FONT_FILES: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/Figtree-Regular.ttf"),
    include_bytes!("../assets/fonts/Figtree-Medium.ttf"),
    include_bytes!("../assets/fonts/Figtree-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Figtree-Bold.ttf"),
];

pub fn color(tone: Tone) -> Hsla {
    rgb(tone.0(&palette())).into()
}

/// What tells the groups of the catalogue apart in a chart. The same in every theme: they were chosen
/// together, so that each is told from those beside it by who does not see every colour too.
pub fn group_color(group: crate::nav::Group) -> Hsla {
    use crate::nav::Group;
    rgb(match group {
        Group::Games => 0x2fb36d,
        Group::Anime => 0x3987e5,
        Group::Manga => 0xd95926,
        Group::Comics => 0xd040c0,
        Group::Films => 0x642edc,
        Group::Series => 0xb8960c,
    })
    .into()
}

/// How much of [`PRIMARY`] its glass takes at the top.
pub fn glow() -> f32 {
    palette().glow
}

/// How much of [`ACCENT`] the edge of that glass takes.
pub fn edge() -> f32 {
    palette().edge
}

/// [`glow`], of [`DANGER`].
const DANGER_GLOW: f32 = 0.55;

/// The light of tinted glass under the pointer, and pressed, against at rest.
const LIT: f32 = 1.25;
const DIMMED: f32 = 0.75;

/// What a theme looks like, to choose it by, whichever is in use.
pub struct Swatch {
    pub page: Hsla,
    pub sidebar: Hsla,
    pub panel: Hsla,
    pub line: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub art: Hsla,
    pub primary: Hsla,
    pub accent: Hsla,
}

pub fn swatch(scheme: Scheme) -> Swatch {
    let palette = palette_of(scheme);
    let hex = |value: u32| rgb(value).into();
    Swatch {
        page: hex(palette.background),
        sidebar: hex(palette.sidebar),
        panel: hex(palette.raised),
        line: hex(palette.border),
        text: hex(palette.strong),
        muted: hex(palette.muted),
        art: hex(palette.no_art),
        primary: hex(palette.primary),
        accent: hex(palette.accent),
    }
}

/// Lifts a menu off the page, dark enough to show on any theme: wide below, tight all round.
pub fn menu_shadow() -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.), px(10.), hsla(0., 0., 0., 0.55)).blur_radius(px(24.)),
        BoxShadow::new(px(0.), px(2.), hsla(0., 0., 0., 0.4)).blur_radius(px(6.)),
    ]
}

pub fn status_color(status: GameStatus) -> Hsla {
    color(match status {
        GameStatus::Playing => Tone(Palette::playing),
        GameStatus::Ongoing => Tone(|p| p.shelves.ongoing),
        GameStatus::Backlog => Tone(|p| p.shelves.backlog),
        GameStatus::Wishlist => Tone(|p| p.shelves.wishlist),
        GameStatus::Paused => Tone(|p| p.shelves.paused),
        GameStatus::Dropped => DANGER,
    })
}

/// The colours of the shelves of the anime, the manga and the comics, those of the games that mean the same.
pub fn media_shelf_color(shelf: MediaShelf) -> Hsla {
    match shelf {
        MediaShelf::Current => status_color(GameStatus::Playing),
        MediaShelf::Planning => status_color(GameStatus::Backlog),
        MediaShelf::Paused => status_color(GameStatus::Paused),
        MediaShelf::Dropped => status_color(GameStatus::Dropped),
        MediaShelf::Done => color(SUCCESS),
        MediaShelf::NoStatus => color(MUTED),
    }
}

pub fn init(cx: &mut App) {
    // Without the font the app still works, in the one of the system.
    let files = FONT_FILES.into_iter().map(Cow::Borrowed).collect();
    let has_font = cx.text_system().add_fonts(files).is_ok();

    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |theme| {
        if has_font {
            theme.font_family = FONT.into();
        }
        theme.font_size = px(14.);
        theme.radius = RADIUS;
        theme.radius_lg = RADIUS_XL;
    });
    apply(Scheme::default(), cx);
    // The kit rebuilds its scrollbars on every change of its theme, the system's own included.
    cx.observe_global::<Theme>(thin_scrollbars).detach();
}

/// Paints the app, and the components of the kit, in a theme.
pub fn apply(scheme: Scheme, cx: &mut App) {
    GENERATION.set(GENERATION.get().wrapping_add(1));
    WAVE.set(None);
    CURRENT.set(*palette_of(scheme));
    paint(cx);
}
fn paint(cx: &mut App) {
    let palette = palette();
    let hex = |value: u32| -> Hsla { rgb(value).into() };
    // The components of the kit are of the glass of `widgets::glass`, as far as it takes one colour.
    let light = |amount: f32| hex(palette.strong).opacity(amount);
    Theme::update(cx, |theme| {
        let colors = &mut theme.colors;
        colors.background = hex(palette.background);
        colors.foreground = hex(palette.text);
        colors.muted = hex(palette.surface);
        colors.muted_foreground = hex(palette.muted);
        colors.border = light(0.1);
        // The edge of a field, and, fainter, its fill.
        colors.input = light(0.16);
        // A line on the edge of what has the focus, and nothing more: the band of 3 pixels the kit
        // adds around it is too strong a light beside glass, and a field needs no more than its edge.
        colors.ring = hex(palette.accent).opacity(0.5);
        theme.focus_ring = false;
        colors.caret = hex(palette.accent);
        colors.selection = hex(palette.primary).opacity(0.4);
        // Lists and tooltips lie over text, so they let nothing through.
        colors.popover = hex(palette.surface).blend(light(0.05));
        colors.popover_foreground = hex(palette.text);
        colors.title_bar = hex(palette.background);
        colors.title_bar_border = hex(palette.border);
        colors.accent = light(0.1);
        colors.accent_foreground = hex(palette.strong);
        colors.overlay = hex(palette.overlay).opacity(0.72);
        colors.progress_bar = hex(palette.primary);
        colors.skeleton = light(0.08);
        colors.switch = light(0.16);
        colors.switch_thumb = hex(palette.strong);

        // What leads or is on is tinted glass. The kit takes its gradients from the tokens, which
        // keep them only while they name the colour of the same field.
        let white = hex(palette.strong);
        // As a single colour, the kit only draws with it the edge of what is under the pointer or on.
        let primary = hex(palette.accent).opacity(palette.edge * 1.6);
        colors.primary = primary;
        colors.primary_foreground = white;
        colors.button_primary = primary;
        colors.button_primary_hover = primary;
        colors.button_primary_active = primary;
        colors.button_primary_foreground = white;
        let danger = hex(palette.danger);
        colors.danger = danger;
        colors.danger_foreground = white;
        colors.button_danger = danger;
        colors.button_danger_hover = danger;
        colors.button_danger_active = danger;
        colors.button_danger_foreground = white;
        let tokens = &mut theme.tokens;
        let accent = |light| ThemeToken::new(primary, tinted(PRIMARY, palette.glow * light));
        tokens.primary = accent(1.);
        tokens.button_primary = accent(1.);
        tokens.button_primary_hover = accent(LIT);
        tokens.button_primary_active = accent(DIMMED);
        let danger_glass = |light| ThemeToken::new(danger, tinted(DANGER, DANGER_GLOW * light));
        tokens.button_danger = danger_glass(1.);
        tokens.button_danger_hover = danger_glass(LIT);
        tokens.button_danger_active = danger_glass(DIMMED);

        colors.secondary = light(0.07);
        colors.secondary_hover = light(0.12);
        colors.secondary_active = light(0.18);
        colors.secondary_foreground = hex(palette.text);
        // The buttons the kit makes itself, such as the one that cancels an alert.
        colors.button = light(0.05);
        colors.button_hover = light(0.12);
        colors.button_active = light(0.18);
        colors.button_foreground = hex(palette.text);
    });
    crate::widgets::prepare_glass(cx);
    thin_scrollbars(cx);
    cx.refresh_windows();
}

/// Scrollbars in the colours of the theme, thinner than the kit's and on a clear track, to fit
/// [`SCROLL_GUTTER`]. When they show is still the kit's, which follows Windows.
fn thin_scrollbars(cx: &mut App) {
    if !cx.has_global::<BaseTheme>() {
        return;
    }
    let thumb = color(MUTED).opacity(0.45);
    let thumb_hover = color(MUTED).opacity(0.8);
    let clear = hsla(0., 0., 0., 0.);
    let base = BaseTheme::global_mut(cx);
    base.scrollbar = base.scrollbar.clone().with_styles(
        ScrollbarStyles::default()
            .track(|track| track.bg(clear).border_color(clear).width(SCROLL_GUTTER))
            .track_hover(|track| track.bg(clear).border_color(clear).width(SCROLL_GUTTER))
            .track_active(|track| track.bg(clear).border_color(clear).width(SCROLL_GUTTER))
            .thumb(|bar| {
                bar.bg(thumb)
                    .width(SCROLL_THUMB)
                    .inset(px(3.))
                    .radius(SCROLL_THUMB)
            })
            .thumb_hover(|bar| {
                (bar.bg(thumb_hover).width(SCROLL_THUMB_HOVER))
                    .inset(px(2.))
                    .radius(SCROLL_THUMB_HOVER)
            })
            .thumb_active(|bar| {
                (bar.bg(thumb_hover).width(SCROLL_THUMB_HOVER))
                    .inset(px(2.))
                    .radius(SCROLL_THUMB_HOVER)
            }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As WCAG defines it.
    fn contrast(one: u32, other: u32) -> f32 {
        let luminance = |hex: u32| {
            let [_, red, green, blue] = hex.to_be_bytes().map(|byte| {
                let value = f32::from(byte) / 255.;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * red + 0.7152 * green + 0.0722 * blue
        };
        let (one, other) = (luminance(one), luminance(other));
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    }

    /// `color` at `amount` over `under`.
    fn over(under: u32, color: u32, amount: f32) -> u32 {
        let (under, color) = (under.to_be_bytes(), color.to_be_bytes());
        let mixed = [0, 1, 2, 3].map(|index| {
            let (from, to) = (f32::from(under[index]), f32::from(color[index]));
            (from + (to - from) * amount) as u8
        });
        u32::from_be_bytes(mixed)
    }

    #[test]
    fn interpolation_preserves_both_palettes() {
        let from = *palette_of(Scheme::Carbon);
        let to = *palette_of(Scheme::Purple);
        for (t, expected) in [(0., from), (1., to)] {
            let frame = mix(from, to, t);
            assert_eq!(frame.primary, expected.primary);
            assert_eq!(frame.background, expected.background);
            assert_eq!(frame.accent, expected.accent);
            assert!((frame.glow - expected.glow).abs() < f32::EPSILON);
        }
    }
    #[test]
    fn every_theme_can_be_read() {
        for scheme in Scheme::ALL {
            let p = palette_of(scheme);
            for (text, under) in [
                (p.text, p.raised),
                (p.muted, p.background),
                (p.muted, p.surface),
                (p.strong, over(p.surface, p.primary, p.glow * LIT)),
                (p.strong, over(p.surface, p.danger, DANGER_GLOW * LIT)),
            ] {
                let ratio = contrast(text, under);
                assert!(
                    ratio >= 4.5,
                    "{scheme:?}: {text:06x} on {under:06x} is {ratio}"
                );
            }
        }
    }
}
