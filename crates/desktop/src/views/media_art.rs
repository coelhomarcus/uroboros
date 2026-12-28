//! The art of an anime, a manga or a comic, in the tab "Arte" of "Editar", laid out as that of a game:
//! a row for its cover and one for its banner, each opening a picker of the images the sites that
//! describe it have, one site at a time.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{WindowExt as _, h_flex, scroll::ScrollableElement as _, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{MediaArt, MediaArtSource, MediaKind, MediaPicture};

use crate::{
    api::{ApiResult, OnSites},
    images::{Cache, ImageSize},
    state::{AppState, flatten},
    theme::{self, TypeScale as _, color},
    views::{
        media::{self, Input as _, Media, of_kind},
        personalize::{self, Act, BANNER, CHANGED, COVER, NONE_CHOSEN, WIDE},
    },
    widgets::{
        Shape, artwork, choice, choices, dialog_body_height, dialog_title, empty_state, placeholder,
    },
};

const GAP: Pixels = px(12.);
/// Rows of tiles shown while the images are looked up.
const WAITING_ROWS: usize = 3;

/// Which of the two images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    Cover,
    Banner,
}

/// What the catalogue has of it now.
struct Current {
    title: String,
    cover: Option<String>,
    banner: Option<String>,
    /// Of the work: a cover of it is veiled while explicit covers are hidden.
    explicit: bool,
    on: OnSites,
}

fn current(kind: MediaKind, id: i64, cx: &App) -> Option<Current> {
    of_kind!(kind, M => {
        let data = M::find(AppState::get(cx), id)?.data().fields();
        Some(Current {
            title: data.title.clone(),
            cover: data.cover_url.cloned(),
            banner: data.banner_url.cloned(),
            explicit: data.cover_explicit,
            on: data.on_sites(),
        })
    })
}

/// Saves `url` as the cover or the banner, or no banner for `None`.
fn save(
    kind: MediaKind,
    id: i64,
    part: Part,
    url: Option<String>,
    window: &mut Window,
    cx: &mut App,
) {
    of_kind!(kind, M => {
        let Some(mut input) = M::find(AppState::get(cx), id).map(|work| work.data().clone()) else {
            return;
        };
        let art = input.fields_mut();
        match part {
            Part::Cover => *art.cover_url = url,
            Part::Banner => *art.banner_url = url,
        }
        media::save::<M>(id, input, CHANGED, window, cx);
    });
}

/// "As do MyAnimeList são as capas como foram publicadas": what there is to know of the covers.
fn about_cover(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Anime | MediaKind::Manga => {
            "Aparece nas estantes, nas listas e na página. As do MyAnimeList são as capas como \
             foram publicadas. Tamanho ideal: 424 × 600 px."
        }
        MediaKind::Comic => {
            "Aparece nas estantes, nas listas e na página. Escolha entre as capas de cada edição, \
             do Comic Vine."
        }
        MediaKind::Film | MediaKind::Series => {
            "Aparece nas estantes, nas listas e na página. Escolha entre os pôsteres do TMDB, em \
             português e em inglês."
        }
    }
}

/// Of the page of what its site has banners for. That of a comic has its cover there, blurred.
fn about_banner(kind: MediaKind) -> Option<&'static str> {
    match kind {
        MediaKind::Anime => Some("Aparece no alto da página do anime, atrás da capa."),
        MediaKind::Manga => Some("Aparece no alto da página do mangá, atrás da capa."),
        MediaKind::Comic => None,
        MediaKind::Film => Some("Aparece no alto da página do filme, atrás da capa."),
        MediaKind::Series => Some("Aparece no alto da página da série, atrás da capa."),
    }
}

/// The rows of the tab "Arte". What they show is read from the state every time they are drawn, so
/// an image chosen in the picker, which opens over the dialog, shows here as soon as it is saved.
pub struct MediaArtRows {
    kind: MediaKind,
    id: i64,
}

impl MediaArtRows {
    pub fn new(kind: MediaKind, id: i64) -> Self {
        Self { kind, id }
    }
}

impl Render for MediaArtRows {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (kind, id) = (self.kind, self.id);
        let Some(now) = current(kind, id, cx) else {
            return v_flex();
        };
        let change = |part| -> Act {
            Rc::new(move |window, cx| MediaArtPicker::open(kind, id, part, window, cx))
        };
        let cover = match &now.cover {
            Some(url) => artwork(
                &now.title,
                Some(url),
                now.explicit,
                Shape::Poster,
                COVER,
                cx,
            )
            .into_any_element(),
            None => personalize::empty("Sem capa.", COVER, Shape::Poster.height(COVER)),
        };
        let on = now.on;
        let is_linked = on != OnSites::default();
        let reset_cover = is_linked
            .then(|| -> Act { Rc::new(move |window, cx| reset_cover(kind, id, on, window, cx)) });
        let banner = match &now.banner {
            Some(url) => personalize::banner(url, cx).into_any_element(),
            None => personalize::empty(NONE_CHOSEN, WIDE, WIDE * BANNER),
        };
        let remove_banner = now.banner.is_some().then(|| -> Act {
            Rc::new(move |window, cx| save(kind, id, Part::Banner, None, window, cx))
        });
        v_flex()
            .pt_1()
            .gap_3()
            .child(personalize::row(
                0,
                "Capa",
                about_cover(kind),
                cover,
                change(Part::Cover),
                reset_cover,
            ))
            .children(about_banner(kind).map(|about| {
                personalize::row(
                    1,
                    "Banner",
                    about,
                    banner,
                    change(Part::Banner),
                    remove_banner,
                )
            }))
            .when(!is_linked, |this| {
                this.child(
                    div()
                        .text_step(theme::CAPTION)
                        .text_color(color(theme::MUTED))
                        .child(format!(
                            "Adicionado só pelo nome, não há imagens para escolher. A aba \
                                 “Buscar informações” acha o dele no {}.",
                            of_kind!(kind, M => media::sites::<M>())
                        )),
                )
            })
    }
}

/// Puts back the cover the sites show by themselves: MyAnimeList's, else AniList's. That of a comic is
/// the first Comic Vine has.
fn reset_cover(kind: MediaKind, id: i64, on: OnSites, window: &mut Window, cx: &mut App) {
    let Some(api) = AppState::get(cx).api() else {
        return;
    };
    let request = api.spawn(move |api| api.media_art(kind, on));
    window
        .spawn(cx, async move |cx| {
            let Ok(art) = flatten(request.await) else {
                return;
            };
            let first = (art.covers.into_iter())
                .find(|picture| picture.source != MediaArtSource::Kitsu)
                .map(|picture| picture.url);
            cx.update(|window, cx| {
                if let Some(url) = first {
                    save(kind, id, Part::Cover, Some(url), window, cx);
                }
            })
            .ok();
        })
        .detach();
}

/// Dialog to choose the cover or the banner among the images of one site at a time, as the art of
/// a game is chosen.
pub struct MediaArtPicker {
    kind: MediaKind,
    id: i64,
    part: Part,
    /// The site whose images are shown, once the user picks one. Before, the first that has some.
    source: Option<MediaArtSource>,
    art: Option<ApiResult<MediaArt>>,
}

impl MediaArtPicker {
    fn open(kind: MediaKind, id: i64, part: Part, window: &mut Window, cx: &mut App) {
        let Some(now) = current(kind, id, cx) else {
            return;
        };
        let api = AppState::get(cx).api();
        let on = now.on;
        let picker = cx.new(|cx| {
            if let Some(api) = api {
                let request = api.spawn(move |api| api.media_art(kind, on));
                cx.spawn(async move |this, cx| {
                    let art = flatten(request.await);
                    this.update(cx, |this: &mut Self, cx| {
                        this.art = Some(art);
                        cx.notify();
                    })
                    .ok();
                })
                .detach();
            }
            Self {
                kind,
                id,
                part,
                source: None,
                art: None,
            }
        });
        crate::widgets::open_dialog(window, cx, move |dialog, _, _| {
            dialog
                .title(dialog_title(
                    match part {
                        Part::Cover => "Escolher capa",
                        Part::Banner => "Escolher banner",
                    },
                    None,
                ))
                .w(theme::DIALOG_LG)
                .centered()
                .child(picker.clone())
        });
    }

    /// The sites that may have this kind of image: MyAnimeList has no banners.
    fn sources(&self) -> &'static [MediaArtSource] {
        match self.part {
            _ if self.kind == MediaKind::Comic => &[MediaArtSource::ComicVine],
            _ if matches!(self.kind, MediaKind::Film | MediaKind::Series) => {
                &[MediaArtSource::Tmdb]
            }
            Part::Cover => &[
                MediaArtSource::Mal,
                MediaArtSource::Kitsu,
                MediaArtSource::Anilist,
            ],
            Part::Banner => &[MediaArtSource::Anilist, MediaArtSource::Kitsu],
        }
    }

    /// The images of this kind, of every site, once they came.
    fn pictures(&self) -> &[MediaPicture] {
        match (&self.art, self.part) {
            (Some(Ok(art)), Part::Cover) => &art.covers,
            (Some(Ok(art)), Part::Banner) => &art.banners,
            _ => &[],
        }
    }

    fn source(&self) -> MediaArtSource {
        let sources = self.sources();
        self.source.unwrap_or_else(|| {
            let pictures = self.pictures();
            (sources.iter().copied())
                .find(|source| pictures.iter().any(|picture| picture.source == *source))
                .unwrap_or(sources[0])
        })
    }

    fn choose(&self, url: String, window: &mut Window, cx: &mut App) {
        window.close_dialog(cx);
        save(self.kind, self.id, self.part, Some(url), window, cx);
    }

    fn options(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let sources = self.sources();
        let shown = self.source();
        h_flex()
            .flex_none()
            .gap_3()
            .child(
                div()
                    .text_step(theme::CAPTION)
                    .text_color(color(theme::MUTED))
                    .child("Imagens do"),
            )
            .child(choices(
                sources.iter().position(|source| *source == shown),
                sources.iter().map(|&source| {
                    choice(source_name(source), source_name(source), shown == source).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.source = Some(source);
                            cx.notify();
                        }),
                    )
                }),
            ))
    }

    /// The columns of the gallery, and the width and height of each tile. The width follows from
    /// the dialog, so a row fills it.
    fn tile_size(&self) -> (f32, Pixels, Pixels, Cache) {
        let (columns, ratio, cache) = match self.part {
            Part::Cover => (5., std::f32::consts::SQRT_2, Cache::Covers),
            Part::Banner => (2., 120. / 370., Cache::Banners),
        };
        let room = theme::DIALOG_LG - theme::DIALOG_FRAME - theme::SCROLL_GUTTER;
        let width = ((room - GAP * (columns - 1.)) / columns).floor();
        (columns, width, (width * ratio).floor(), cache)
    }

    fn gallery(&self, cx: &mut Context<Self>) -> AnyElement {
        let source = self.source();
        let name = source_name(source);
        let (columns, width, height, cache) = self.tile_size();
        match &self.art {
            // The tiles that will come, in their places, so that nothing moves when they do.
            None => {
                let tiles = (0..columns as usize * WAITING_ROWS)
                    .map(|_| placeholder().w(width).h(height).rounded(theme::RADIUS));
                return v_flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .pr(theme::SCROLL_GUTTER)
                    .child(h_flex().flex_none().flex_wrap().gap(GAP).children(tiles))
                    .into_any_element();
            }
            Some(Err(error)) => {
                return empty_state(
                    IconName::TriangleAlert,
                    "Não foi possível buscar imagens",
                    error.to_string(),
                )
                .into_any_element();
            }
            Some(Ok(_)) => {}
        }
        let urls: Vec<String> = (self.pictures().iter())
            .filter(|picture| picture.source == source)
            .map(|picture| picture.url.clone())
            .collect();
        if urls.is_empty() {
            if source == MediaArtSource::Mal && !AppState::get(cx).integrations.mal {
                return empty_state(
                    IconName::KeyRound,
                    "Falta o Client ID do MyAnimeList",
                    "Coloque o Client ID do MyAnimeList em Configurações > Integrações, onde está \
                     o passo a passo.",
                )
                .into_any_element();
            }
            return empty_state(
                IconName::ImageOff,
                "Nenhuma imagem",
                format!("O {name} não tem imagens para mostrar aqui. Troque a fonte."),
            )
            .into_any_element();
        }
        // A cover of a work for adults is veiled, as everywhere, while explicit covers are hidden.
        let veiled = self.part == Part::Cover
            && current(self.kind, self.id, cx).is_some_and(|now| now.explicit)
            && !AppState::get(cx).config.show_explicit_covers;
        let size = match veiled {
            true => ImageSize::Blur,
            false => ImageSize::Cover,
        };
        let is_cover = self.part == Part::Cover;
        let tiles: Vec<_> = (urls.into_iter().enumerate())
            .map(|(index, url)| {
                let image = cache.load(&url, size, cx);
                div()
                    .id(("media-artwork", index))
                    .relative()
                    .w(width)
                    .h(height)
                    .rounded(theme::RADIUS)
                    .overflow_hidden()
                    .bg(color(theme::RAISED))
                    .cursor_pointer()
                    .hover(|this| this.opacity(0.8))
                    .children(image.map(|image| {
                        img(image)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .rounded(theme::RADIUS)
                            // Covers come in every proportion, and are chosen by the whole of them.
                            .object_fit(match is_cover {
                                true => ObjectFit::Contain,
                                false => ObjectFit::Cover,
                            })
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.choose(url.clone(), window, cx);
                    }))
            })
            .collect();
        v_flex()
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .pr(theme::SCROLL_GUTTER)
            .child(h_flex().flex_none().flex_wrap().gap(GAP).children(tiles))
            .into_any_element()
    }
}

impl Render for MediaArtPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (_, t) = crate::motion::changed(
            "media-artwork-results",
            (self.source(), self.art.is_some()),
            crate::motion::NORMAL,
            window,
            cx,
        );
        v_flex()
            .h(dialog_body_height(px(580.), false, window))
            .pt_2()
            .gap_4()
            .child(self.options(cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .opacity(t)
                    .relative()
                    .top(crate::motion::distance(cx, 4.) * (1. - t))
                    .child(self.gallery(cx)),
            )
    }
}

fn source_name(source: MediaArtSource) -> &'static str {
    match source {
        MediaArtSource::Mal => "MyAnimeList",
        MediaArtSource::Kitsu => "Kitsu",
        MediaArtSource::Anilist => "AniList",
        MediaArtSource::ComicVine => "Comic Vine",
        MediaArtSource::Tmdb => "TMDB",
    }
}
