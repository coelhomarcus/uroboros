//! The screenshots of a game: one large, and all of them in a strip to choose from.

use chrono::Local;
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, WindowExt as _, h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{GalleryImage, GalleryOwner, Screenshot};

use crate::{
    api::Subject,
    hint::Hint as _,
    images::{self, Cache, ImageSize, Picture},
    nav::Group,
    state::{AppState, Presentation},
    theme::{self, TypeScale as _, color},
    widgets::{Glassy as _, accent, accent_outline, aspect_ratio, dialog_title, placeholder},
};

const RATIO: f32 = 16. / 9.;
const THUMB_WIDTH: Pixels = px(116.);
const STRIP_HEIGHT: Pixels = px(66.);
const GAP: Pixels = px(8.);
/// Under the strip of the user's own: the note and when the image came.
const DETAILS_HEIGHT: Pixels = px(64.);

/// The screenshots the user wants to see, and how many were left out for being explicit.
pub fn shown(screenshots: &[Screenshot], cx: &App) -> (Vec<Screenshot>, usize) {
    let show_explicit = AppState::get(cx).config.show_explicit_covers;
    let shown: Vec<Screenshot> = screenshots
        .iter()
        .filter(|shot| show_explicit || !shot.explicit)
        .cloned()
        .collect();
    let hidden = screenshots.len() - shown.len();
    (shown, hidden)
}

/// Whose pictures a gallery shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// The screenshots the stores have of a game.
    Store(Subject),
    /// The images the user added.
    Album(Album),
}

/// Which of the user's own images.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Album {
    /// Every one, the latest first.
    All,
    /// Those of every game, anime, manga or comic, the latest first.
    Of(Group),
    /// Those of one of them, in the order they were added.
    One(GalleryOwner),
}

impl Album {
    fn holds(self, owner: GalleryOwner) -> bool {
        match self {
            Self::All => true,
            Self::Of(group) => Group::of(owner) == group,
            Self::One(one) => owner == one,
        }
    }
}

impl Source {
    fn title(&self) -> &'static str {
        match self {
            Self::Store(_) => "Imagens da Loja",
            Self::Album(Album::One(_)) => "Capturas",
            Self::Album(Album::All) => "Todas as capturas",
            Self::Album(Album::Of(Group::Games)) => "Capturas de jogos",
            Self::Album(Album::Of(Group::Anime)) => "Capturas de animes",
            Self::Album(Album::Of(Group::Manga)) => "Capturas de mangás",
            Self::Album(Album::Of(Group::Comics)) => "Capturas de quadrinhos",
            Self::Album(Album::Of(Group::Films)) => "Capturas de filmes",
            Self::Album(Album::Of(Group::Series)) => "Capturas de séries",
        }
    }

    /// Which of the user's own images it shows. None for a store.
    fn album(&self) -> Option<Album> {
        match self {
            Self::Store(_) => None,
            Self::Album(album) => Some(*album),
        }
    }
}

/// The images of `album`, in its order, each as the viewer takes a screenshot.
pub fn album(album: Album, cx: &App) -> Vec<(GalleryImage, Screenshot)> {
    let gallery = &AppState::get(cx).library.gallery;
    let mut images: Vec<&GalleryImage> = (gallery.iter())
        .filter(|image| album.holds(image.owner))
        .collect();
    if !matches!(album, Album::One(_)) {
        images.sort_by(|a, b| b.added_at.cmp(&a.added_at).then(b.id.cmp(&a.id)));
    }
    (images.into_iter())
        .filter_map(|image| {
            let url = images::album_url(&crate::album::path(image).ok()?);
            let shot = Screenshot {
                thumb_url: url.clone(),
                url,
                explicit: false,
            };
            Some((image.clone(), shot))
        })
        .collect()
}

/// Opens the pictures as large as the window allows, starting at `index`.
pub fn open_viewer(source: Source, index: usize, window: &mut Window, cx: &mut App) {
    let title = SharedString::from(source.title());
    let details = source.album().is_some();
    let gallery = cx.new(|cx| Gallery::new(source, index, true, cx));
    let focus = gallery.read(cx).focus_handle.clone();
    crate::widgets::open_dialog(window, cx, move |dialog, window, _| {
        dialog
            .title(dialog_title(title.clone(), None))
            .w(viewer_width(window, details) + theme::DIALOG_FRAME)
            .centered()
            .child(gallery.clone())
    });
    // The dialog takes the focus when it opens, and the arrow keys need it here.
    window.defer(cx, move |window, cx| window.focus(&focus, cx));
}

/// The widest the large image can be with the title and the strip, and the details of the user's own
/// images, still on the screen.
fn viewer_width(window: &Window, details: bool) -> Pixels {
    let size = window.viewport_size();
    let below = if details {
        DETAILS_HEIGHT + GAP
    } else {
        px(0.)
    };
    let height = size.height - px(120.) - STRIP_HEIGHT - GAP - below;
    (height * RATIO)
        .min(size.width - px(80.))
        .max(px(480.))
        .floor()
}

/// How tall a gallery `width` wide is: the screenshot and the strip under it.
pub fn height(width: Pixels) -> Pixels {
    (width / RATIO).floor() + GAP + STRIP_HEIGHT
}

/// The widest a gallery can be to stand within `height`.
pub fn width_within(height: Pixels) -> Pixels {
    ((height - GAP - STRIP_HEIGHT) * RATIO).floor()
}

pub struct Gallery {
    source: Source,
    selected: usize,
    direction: f32,
    /// Fills the window, instead of a part of a dialog.
    is_viewer: bool,
    /// The picture alone over the whole window, which a click on it in the viewer opens.
    is_whole: bool,
    /// Set by the owner. The viewer decides its own.
    width: Pixels,
    strip: ScrollHandle,
    focus_handle: FocusHandle,
    _state_changed: Subscription,
}

impl Gallery {
    pub fn new(source: Source, selected: usize, is_viewer: bool, cx: &mut Context<Self>) -> Self {
        let strip = ScrollHandle::new();
        strip.scroll_to_item(selected);
        Self {
            source,
            selected,
            direction: 1.,
            is_viewer,
            is_whole: false,
            width: px(640.),
            strip,
            focus_handle: cx.focus_handle(),
            _state_changed: cx.observe(&AppState::global(cx), |_, _, cx| cx.notify()),
        }
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus_handle.clone()
    }

    pub fn set_width(&mut self, width: Pixels, cx: &mut Context<Self>) {
        if self.width != width {
            self.width = width;
            cx.notify();
        }
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        self.direction = if index < self.selected { -1. } else { 1. };
        self.selected = index;
        self.strip.scroll_to_item(index);
        cx.notify();
    }

    /// Goes `step` screenshots ahead, around the end.
    fn advance(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.pictures(cx).0.len();
        if count > 0 {
            let step = if forward { 1 } else { count - 1 };
            self.select((self.selected + step) % count, cx);
            self.direction = if forward { 1. } else { -1. };
        }
    }

    fn arrow(&self, forward: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (id, icon) = if forward {
            ("next-shot", IconName::ChevronRight)
        } else {
            ("previous-shot", IconName::ChevronLeft)
        };
        h_flex()
            .absolute()
            .top_0()
            .bottom_0()
            .map(|this| {
                if forward {
                    this.right_3()
                } else {
                    this.left_3()
                }
            })
            .child(
                h_flex()
                    .id(id)
                    .size_10()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .bg(color(theme::BACKGROUND).opacity(0.6))
                    .text_color(color(theme::STRONG))
                    .hover(|this| this.bg(accent()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // The picture under the arrow opens the viewer when clicked.
                        cx.stop_propagation();
                        this.advance(forward, cx);
                    }))
                    .child(Icon::new(icon).size_5()),
            )
    }

    fn stage(
        &self,
        shots: &[Screenshot],
        hidden: usize,
        width: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let count = shots.len();
        let shot = &shots[self.selected];
        let pill = || {
            h_flex()
                .absolute()
                .bottom_3()
                .gap_1()
                .px_2()
                .py_0p5()
                .rounded_full()
                .text_step(theme::LABEL)
                .text_color(color(theme::STRONG))
                .bg(color(theme::BACKGROUND).opacity(0.7))
        };
        let size = if self.is_viewer {
            ImageSize::Hero
        } else {
            ImageSize::Large
        };
        // Seen once and rarely again, and the biggest files there are: memory only, so they do
        // not push the covers out of the disk cache.
        let picture = images::picture_transient(&shot.url, size, cx);
        // Starts the download of the one the arrow shows next.
        images::load_transient(&shots[(self.selected + 1) % count].url, size, cx);
        let (image, missing) = match picture {
            Picture::Ready(image) => (Some(image), false),
            // The thumbnail stands in, so something is there at once.
            Picture::Loading => (
                Cache::Screenshots.load(&shot.thumb_url, ImageSize::Cover, cx),
                false,
            ),
            Picture::Missing => (None, true),
        };
        let loading = image.is_none() && !missing;
        // Older games are not 16:9, and cropping would cut off what they show: the bars at the sides
        // take the colours of the picture instead.
        let backdrop = (image.as_ref())
            .filter(|image| (aspect_ratio(image) / RATIO - 1.).abs() > 0.02)
            .and_then(|_| images::load_transient(&shot.thumb_url, ImageSize::Blur, cx));
        let direction = self.direction;
        let selected = self.selected;
        let label = format!("{} / {count}", self.selected + 1);
        let view = cx.entity();
        let whole_view = view.clone();
        div()
            .id("stage")
            .relative()
            .flex_none()
            .w(width)
            .h((width / RATIO).floor())
            .rounded(theme::RADIUS)
            .overflow_hidden()
            .bg(color(theme::RAISED))
            .when(loading, |this| {
                this.child(placeholder().absolute().inset_0().size_full())
            })
            .when(missing, |this| {
                this.flex()
                    .items_center()
                    .justify_center()
                    .text_color(color(theme::MUTED))
                    .child(Icon::new(IconName::ImageOff).size_8())
            })
            .children(backdrop.map(|image| {
                img(image)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(theme::RADIUS)
                    .opacity(0.45)
                    .object_fit(ObjectFit::Cover)
            }))
            .child(crate::motion::draw(move |w, cx| {
                let explicit = AppState::get(cx).config.show_explicit_covers;
                let retained = w.use_keyed_state(
                    ("displayed", usize::from(explicit)),
                    cx,
                    |_, _| None::<Frame>,
                );
                let current = retained.update(cx, |last, _| {
                    if !loading {
                        *last = image.map(|image| Frame(image, selected));
                    }
                    last.clone()
                });
                let (old, t) = crate::motion::changed(
                    ("slide", usize::from(explicit)),
                    current.clone(),
                    crate::motion::MEDIUM,
                    w,
                    cx,
                );
                let previous = old.flatten();
                let shift = crate::motion::distance(cx, 16. * direction)
                    * if previous.as_ref().is_some_and(|frame| frame.1 != selected) {
                        1.
                    } else {
                        0.
                    };
                let picture = |image, opacity, x| {
                    img(image)
                        .absolute()
                        .top_0()
                        .left(x)
                        .size_full()
                        .rounded(theme::RADIUS)
                        .opacity(opacity)
                        .object_fit(ObjectFit::Contain)
                };
                div()
                    .absolute()
                    .inset_0()
                    .children(previous.map(|frame| picture(frame.0, 1. - t, -shift * t)))
                    .children(current.map(|frame| picture(frame.0, t, shift * (1. - t))))
            }))
            .cursor_pointer()
            .when(!self.is_viewer, |this| {
                this.on_click(move |_, window, cx| {
                    let gallery = view.read(cx);
                    let (source, index) = (gallery.source.clone(), gallery.selected);
                    open_viewer(source, index, window, cx);
                })
            })
            .when(self.is_viewer, |this| {
                this.hint("Ver a imagem inteira").on_click(move |_, _, cx| {
                    whole_view.update(cx, |gallery, cx| {
                        gallery.is_whole = true;
                        cx.notify();
                    })
                })
            })
            .when(count > 1, |this| {
                this.child(self.arrow(false, cx))
                    .child(self.arrow(true, cx))
            })
            .child(pill().right_3().child(crate::motion::counter(label)))
            // Over the picture, since a dialog has no room for a line more under the strip.
            .when(hidden > 0, |this| {
                this.child(
                    pill()
                        .left_3()
                        .id("hidden")
                        .child(Icon::new(IconName::EyeOff).size(px(13.)))
                        .child(hidden.to_string())
                        .hint(hidden_note(hidden)),
                )
            })
    }

    /// The picture as large as the window, over a dark veil, with the arrows to go on. A click or
    /// Esc puts it back in the viewer.
    fn whole(
        &self,
        shots: &[Screenshot],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let viewport = window.viewport_size();
        let picture = images::picture_transient(&shots[self.selected].url, ImageSize::Hero, cx);
        let image = match picture {
            Picture::Ready(image) => Some(image),
            _ => Cache::Screenshots.load(&shots[self.selected].thumb_url, ImageSize::Cover, cx),
        };
        let count = shots.len();
        deferred(
            anchored().position(Point::default()).child(
                div()
                    .id("whole-picture")
                    .relative()
                    .occlude()
                    .w(viewport.width)
                    .h(viewport.height)
                    .p_6()
                    .bg(color(theme::BACKGROUND).opacity(0.96))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.is_whole = false;
                        cx.notify();
                    }))
                    .children(
                        image.map(|image| img(image).size_full().object_fit(ObjectFit::Contain)),
                    )
                    .when(count > 1, |this| {
                        this.child(self.arrow(false, cx))
                            .child(self.arrow(true, cx))
                    })
                    .child(
                        div()
                            .absolute()
                            .right_6()
                            .bottom_6()
                            .px_2()
                            .py_0p5()
                            .rounded_full()
                            .text_step(theme::LABEL)
                            .text_color(color(theme::STRONG))
                            .bg(color(theme::BACKGROUND).opacity(0.7))
                            .child(format!("{} / {count} · Esc para voltar", self.selected + 1)),
                    ),
            ),
        )
        .with_priority(10)
    }

    fn strip(
        &self,
        shots: &[Screenshot],
        width: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let thumbs: Vec<_> = shots
            .iter()
            .enumerate()
            .map(|(index, shot)| {
                let selected = index == self.selected;
                thumb(("shot", index), shot, THUMB_WIDTH, STRIP_HEIGHT, cx)
                    // Drawn over the picture, so that it has the same size and corners either way.
                    .when(selected, |this| {
                        this.child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded(theme::RADIUS_SM)
                                .border_2()
                                .border_color(accent_outline()),
                        )
                    })
                    .opacity(if selected { 1. } else { 0.6 })
                    .hover(|this| this.opacity(1.))
                    .on_click(cx.listener(move |this, _, _, cx| this.select(index, cx)))
            })
            .collect();
        h_flex()
            .id("strip")
            .flex_none()
            .w(width)
            .gap(GAP)
            .overflow_x_scroll()
            .track_scroll(&self.strip)
            .children(thumbs)
    }
}

/// A screenshot to click on.
pub fn thumb(
    id: impl Into<ElementId>,
    shot: &Screenshot,
    width: Pixels,
    height: Pixels,
    cx: &mut App,
) -> Stateful<Div> {
    let picture = Cache::Screenshots.picture(&shot.thumb_url, ImageSize::Cover, cx);
    div()
        .id(id)
        .relative()
        .flex_none()
        .w(width)
        .h(height)
        .rounded(theme::RADIUS_SM)
        .overflow_hidden()
        .bg(color(theme::RAISED))
        .cursor_pointer()
        .map(|this| match picture {
            Picture::Ready(image) => this.child(
                // Out of the flow, where an image takes the height of its own proportions, not that of
                // the frame, which then cuts its corners off.
                crate::motion::draw(move |w, cx| {
                    let t = images::arrival(&image, cx);
                    if t < 1. {
                        w.request_animation_frame();
                    }
                    img(image)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .rounded(theme::RADIUS_SM)
                        .opacity(t)
                        .object_fit(ObjectFit::Cover)
                }),
            ),
            Picture::Loading => this.child(placeholder().size_full()),
            Picture::Missing => this,
        })
}

/// What a gallery has to show, how many were left out for being explicit, and what to say when
/// there is nothing: `None` while it is still being looked for.
type Pictures = (
    Vec<Screenshot>,
    usize,
    Option<(&'static str, Option<SharedString>)>,
);

impl Gallery {
    fn pictures(&self, cx: &App) -> Pictures {
        let subject = match &self.source {
            Source::Album(which) => {
                let shots = album(*which, cx).into_iter().map(|(_, shot)| shot);
                let shots = shots.collect();
                return (shots, 0, Some(("Sem capturas.", None)));
            }
            Source::Store(subject) => subject,
        };
        match AppState::get(cx).presentations.get(subject) {
            Some(Presentation::Ready(showcase)) => {
                let (shots, hidden) = shown(&showcase.screenshots, cx);
                (
                    shots,
                    hidden,
                    Some(("As lojas não têm imagens desse jogo.", None)),
                )
            }
            Some(Presentation::Failed(error)) => (
                vec![],
                0,
                Some((
                    "Não foi possível buscar as imagens da loja.",
                    Some(error.clone()),
                )),
            ),
            Some(Presentation::Pending) | None => (vec![], 0, None),
        }
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown_album = self.source.album().filter(|_| self.is_viewer);
        let width = if self.is_viewer {
            viewer_width(window, shown_album.is_some())
        } else {
            self.width
        };
        let (shots, hidden, problem) = self.pictures(cx);
        let frame = v_flex()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                match event.keystroke.key.as_str() {
                    "left" => this.advance(false, cx),
                    "right" => this.advance(true, cx),
                    "escape" if this.is_whole => {
                        this.is_whole = false;
                        cx.notify();
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .flex_none()
            .w(width)
            .gap(GAP);
        if shots.is_empty() {
            let height = (width / RATIO).floor();
            return match problem {
                Some((text, reason)) => frame
                    .child(
                        v_flex()
                            .id("no-shots")
                            .when_some(reason, |this, reason| this.hint(reason))
                            .w(width)
                            .h(height)
                            .items_center()
                            .justify_center()
                            .gap_2()
                            .rounded(theme::RADIUS)
                            .bg(color(theme::RAISED))
                            .text_color(color(theme::MUTED))
                            .child(Icon::new(IconName::ImageOff).size_8())
                            .child(text),
                    )
                    .when(hidden > 0, |this| {
                        this.child(
                            div()
                                .text_step(theme::CAPTION)
                                .text_color(color(theme::MUTED))
                                .child(hidden_note(hidden)),
                        )
                    }),
                None => frame
                    .child(placeholder().w(width).h(height).rounded(theme::RADIUS))
                    .child(placeholder().w(width).h(STRIP_HEIGHT)),
            };
        }
        // The setting that hides explicit ones may have changed meanwhile.
        self.selected = self.selected.min(shots.len() - 1);
        let whole = (self.is_viewer && self.is_whole).then(|| self.whole(&shots, window, cx));
        frame
            .children(whole)
            .child(self.stage(&shots, hidden, width, cx))
            .when(shots.len() > 1, |this| {
                this.child(self.strip(&shots, width, cx))
            })
            .children(shown_album.and_then(|which| {
                let image = album(which, cx).into_iter().nth(self.selected)?.0;
                // Among those of others, each says what it is of.
                let named = !matches!(which, Album::One(_));
                Some(details(&image, &shots[self.selected], width, named, cx))
            }))
    }
}

fn hidden_note(hidden: usize) -> String {
    format!("{hidden} com conteúdo explícito. Dá para mostrar em Configurações.")
}

/// What is known of one of the user's own images: what they wrote about it, when it came, how large
/// it is, and the button to write about it.
fn details(
    image: &GalleryImage,
    shot: &Screenshot,
    width: Pixels,
    named: bool,
    cx: &mut App,
) -> Div {
    let added = image.added_at.with_timezone(&Local);
    let owner = image.owner;
    let title = (named)
        .then(|| AppState::get(cx).title_of(owner).map(str::to_owned))
        .flatten();
    let icon = (title.is_some()).then(|| crate::widgets::owner_icon(owner, px(16.), cx));
    let mut facts = vec![format!(
        "Adicionada em {} às {}",
        added.format("%d/%m/%Y"),
        added.format("%H:%M")
    )];
    // Read off the picture in sight, which the viewer has loaded already.
    if let Picture::Ready(picture) = images::picture_transient(&shot.url, ImageSize::Hero, cx) {
        let size = picture.size(0);
        facts.push(format!("{} × {}", size.width.0, size.height.0));
    }
    facts.push(image.format.to_uppercase());
    let has_note = !image.note.is_empty();
    let id = image.id;
    h_flex()
        .flex_none()
        .w(width)
        .h(DETAILS_HEIGHT)
        .gap_4()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(
                    div()
                        .text_step(theme::BODY)
                        .text_color(color(if has_note { theme::TEXT } else { theme::MUTED }))
                        .line_clamp(2)
                        .text_ellipsis()
                        .child(if has_note {
                            image.note.clone()
                        } else {
                            "Sem anotação.".to_owned()
                        }),
                )
                .child(
                    h_flex()
                        .gap_1p5()
                        .min_w_0()
                        .text_step(theme::CAPTION)
                        .text_color(color(theme::MUTED))
                        .children(title.map(|title| {
                            // Leads to its page, closing the viewer over this one.
                            h_flex()
                                .id(("of-owner", id as u64))
                                .flex_none()
                                .max_w(px(320.))
                                .gap_1p5()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(theme::TEXT))
                                .cursor_pointer()
                                .hover(|this| this.text_color(color(theme::STRONG)))
                                .hint("Abrir a página")
                                .on_click(move |_, window, cx| {
                                    window.close_all_dialogs(cx);
                                    AppState::open_owner(owner, cx);
                                })
                                .children(icon)
                                .child(div().min_w_0().truncate().child(title))
                        }))
                        .child(div().min_w_0().truncate().child(facts.join(" · "))),
                ),
        )
        .child(
            crate::widgets::Button::new(("note", id as u64))
                .glassy()
                .icon(IconName::Pencil)
                .label(if has_note {
                    "Editar anotação"
                } else {
                    "Anotar"
                })
                .on_click(move |_, window, cx| {
                    crate::views::captures::NoteForm::open(id, window, cx);
                }),
        )
}

#[derive(Clone)]
struct Frame(std::sync::Arc<RenderImage>, usize);
impl PartialEq for Frame {
    fn eq(&self, other: &Self) -> bool {
        self.0.id == other.0.id
    }
}
