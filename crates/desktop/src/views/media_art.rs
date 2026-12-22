//! Dialog to choose the cover or the banner of an anime or a manga among those MyAnimeList, Kitsu
//! and AniList have, as the art of a game is chosen in "Personalizar". The one in use is marked.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, WindowExt as _, h_flex, scroll::ScrollableElement as _, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{MediaArt, MediaArtSource, MediaKind, MediaPicture};

use crate::{
    api::ApiResult,
    edit::Edit,
    images::{Cache, ImageSize},
    state::{AppState, flatten, save_media},
    theme::{self, TypeScale as _, color},
    toast,
    widgets::{
        Shape, accent_outline, artwork, choice, choices, dialog_body_height, dialog_title,
        empty_state, frosted, placeholder,
    },
};

const GAP: Pixels = px(12.);
/// Rows of tiles shown while the sites are asked.
const WAITING_ROWS: usize = 2;
/// Of the banners of AniList and Kitsu, about four times as wide as they are tall.
const BANNER: f32 = 0.24;

/// Which of the two is being chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    Cover,
    Banner,
}

pub struct MediaArtPicker {
    kind: MediaKind,
    id: i64,
    part: Part,
    art: Option<ApiResult<MediaArt>>,
}

/// What the catalogue has of it now: its title, its cover and its banner, and whether its cover is
/// for adults.
struct Current {
    title: String,
    cover: Option<String>,
    banner: Option<String>,
    explicit: bool,
}

impl MediaArtPicker {
    /// Only for one linked to AniList or to MyAnimeList, which say where to look.
    pub fn open(kind: MediaKind, id: i64, window: &mut Window, cx: &mut App) {
        let state = AppState::get(cx);
        let ids = match kind {
            MediaKind::Anime => state.anime(id).map(|a| (a.data.anilist_id, a.data.mal_id)),
            MediaKind::Manga => state.manga(id).map(|m| (m.data.anilist_id, m.data.mal_id)),
        };
        let Some((anilist_id, mal_id)) = ids else {
            return;
        };
        let api = state.api();
        let picker = cx.new(|cx| {
            if let Some(api) = api {
                let request = api.spawn(move |api| api.media_art(kind, anilist_id, mal_id));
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
                part: Part::Cover,
                art: None,
            }
        });
        crate::widgets::open_dialog(window, cx, move |dialog, _, _| {
            dialog
                .title(dialog_title("Personalizar", None))
                .w(theme::DIALOG_LG)
                .centered()
                .child(picker.clone())
        });
    }

    fn current(&self, cx: &App) -> Option<Current> {
        let state = AppState::get(cx);
        match self.kind {
            MediaKind::Anime => state.anime(self.id).map(|anime| Current {
                title: anime.data.title.clone(),
                cover: anime.data.cover_url.clone(),
                banner: anime.data.banner_url.clone(),
                explicit: anime.data.cover_explicit,
            }),
            MediaKind::Manga => state.manga(self.id).map(|manga| Current {
                title: manga.data.title.clone(),
                cover: manga.data.cover_url.clone(),
                banner: manga.data.banner_url.clone(),
                explicit: manga.data.cover_explicit,
            }),
        }
    }

    /// Saves `url` as the cover or the banner, or no banner at all for `None`.
    fn choose(&self, url: Option<String>, window: &mut Window, cx: &mut App) {
        window.close_dialog(cx);
        let (kind, id, part) = (self.kind, self.id, self.part);
        let state = AppState::get(cx);
        let done = match part {
            Part::Cover => "Capa trocada",
            Part::Banner => "Banner trocado",
        };
        let set = move |cover: &mut Option<String>, banner: &mut Option<String>| match part {
            Part::Cover => *cover = url,
            Part::Banner => *banner = url,
        };
        let saved = move |result: ApiResult<Edit>, window: &mut Window, cx: &mut App| {
            if let Ok(edit) = result {
                toast::success(done, window, cx);
                AppState::global(cx).update(cx, |state, cx| state.apply(vec![edit], cx));
            }
        };
        match kind {
            MediaKind::Anime => {
                let Some(mut input) = state.anime(id).map(|anime| anime.data.clone()) else {
                    return;
                };
                set(&mut input.cover_url, &mut input.banner_url);
                save_media(
                    kind,
                    id,
                    window,
                    cx,
                    move |api| async move { api.update_anime(id, input).await.map(Edit::from) },
                    saved,
                );
            }
            MediaKind::Manga => {
                let Some(mut input) = state.manga(id).map(|manga| manga.data.clone()) else {
                    return;
                };
                set(&mut input.cover_url, &mut input.banner_url);
                save_media(
                    kind,
                    id,
                    window,
                    cx,
                    move |api| async move { api.update_manga(id, input).await.map(Edit::from) },
                    saved,
                );
            }
        }
    }

    fn tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let parts = [(Part::Cover, "Capa"), (Part::Banner, "Banner")];
        choices(
            parts.iter().position(|(part, _)| *part == self.part),
            parts.into_iter().map(|(part, label)| {
                choice(label, label, self.part == part).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.part = part;
                        cx.notify();
                    },
                ))
            }),
        )
    }

    /// The columns of the gallery and the size of each tile, so that a row fills the dialog.
    fn tile_size(&self) -> (usize, Pixels, Pixels) {
        let (columns, ratio) = match self.part {
            Part::Cover => (5., Shape::Tall.height(px(1.)).as_f32()),
            Part::Banner => (2., BANNER),
        };
        let room = theme::DIALOG_LG - theme::DIALOG_FRAME - theme::SCROLL_GUTTER;
        let width = ((room - GAP * (columns - 1.)) / columns).floor();
        (columns as usize, width, (width * ratio).floor())
    }

    fn gallery(&self, cx: &mut Context<Self>) -> AnyElement {
        let (columns, width, height) = self.tile_size();
        let art = match &self.art {
            // The tiles that will come, in their places, so that nothing moves when they do.
            None => {
                let tiles = (0..columns * WAITING_ROWS)
                    .map(|_| placeholder().w(width).h(height).rounded(theme::RADIUS));
                return h_flex()
                    .flex_none()
                    .flex_wrap()
                    .gap(GAP)
                    .pr(theme::SCROLL_GUTTER)
                    .children(tiles)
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
            Some(Ok(art)) => art,
        };
        let Some(current) = self.current(cx) else {
            return div().into_any_element();
        };
        let (pictures, chosen) = match self.part {
            Part::Cover => (&art.covers, current.cover.clone()),
            Part::Banner => (&art.banners, current.banner.clone()),
        };
        if pictures.is_empty() {
            return empty_state(
                IconName::ImageOff,
                "Nenhuma imagem",
                match self.part {
                    Part::Cover => "Nenhum dos sites tem uma capa para mostrar.",
                    Part::Banner => "Nem o AniList nem o Kitsu têm um banner dele.",
                },
            )
            .into_any_element();
        }
        let mut tiles: Vec<AnyElement> = Vec::new();
        // A banner can also be none, which the page shows without.
        if self.part == Part::Banner {
            tiles.push(self.no_banner(width, height, chosen.is_none(), cx));
        }
        for (index, picture) in pictures.iter().enumerate() {
            let is_chosen = chosen.as_deref() == Some(picture.url.as_str());
            let image = match self.part {
                Part::Cover => artwork(
                    &current.title,
                    Some(&picture.url),
                    current.explicit,
                    Shape::Tall,
                    width,
                    cx,
                )
                .into_any_element(),
                Part::Banner => banner(&picture.url, width, height, cx).into_any_element(),
            };
            let url = picture.url.clone();
            tiles.push(
                tile(("media-art", index), width, height, is_chosen)
                    .child(image)
                    .child(source_mark(picture))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.choose(Some(url.clone()), window, cx);
                    }))
                    .into_any_element(),
            );
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .pr(theme::SCROLL_GUTTER)
            .child(h_flex().flex_none().flex_wrap().gap(GAP).children(tiles))
            .into_any_element()
    }

    fn no_banner(
        &self,
        width: Pixels,
        height: Pixels,
        is_chosen: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        tile("no-banner", width, height, is_chosen)
            .child(
                v_flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap_1p5()
                    .border_1()
                    .border_color(color(theme::BORDER))
                    .rounded(theme::RADIUS)
                    .text_step(theme::CAPTION)
                    .text_color(color(theme::MUTED))
                    .child(Icon::new(IconName::ImageOff).size_5())
                    .child("Sem banner"),
            )
            .on_click(cx.listener(|this, _, window, cx| this.choose(None, window, cx)))
            .into_any_element()
    }
}

impl Render for MediaArtPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (_, t) = crate::motion::changed(
            "media-art",
            (self.part, self.art.is_some()),
            crate::motion::NORMAL,
            window,
            cx,
        );
        v_flex()
            .h(dialog_body_height(px(520.), false, window))
            .pt_2()
            .gap_4()
            .child(self.tabs(cx))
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

/// A choice of the gallery, outlined when it is the one in use.
fn tile(id: impl Into<ElementId>, width: Pixels, height: Pixels, is_chosen: bool) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .flex_none()
        .w(width)
        .h(height)
        .rounded(theme::RADIUS)
        .cursor_pointer()
        .hover(|this| this.opacity(0.85))
        .when(is_chosen, |this| {
            this.child(
                div()
                    .absolute()
                    .inset(px(-3.))
                    .rounded(theme::RADIUS + px(3.))
                    .border_2()
                    .border_color(accent_outline()),
            )
        })
}

fn banner(url: &str, width: Pixels, height: Pixels, cx: &mut App) -> Div {
    div()
        .relative()
        .w(width)
        .h(height)
        .rounded(theme::RADIUS)
        .overflow_hidden()
        .bg(color(theme::RAISED))
        .children(Cache::Banners.load(url, ImageSize::Cover, cx).map(|image| {
            img(image)
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Cover)
        }))
}

/// Which site has it, in a corner of the picture.
fn source_mark(picture: &MediaPicture) -> Div {
    let name = match picture.source {
        MediaArtSource::Mal => "MyAnimeList",
        MediaArtSource::Kitsu => "Kitsu",
        MediaArtSource::Anilist => "AniList",
    };
    frosted(div())
        .absolute()
        .left_1p5()
        .bottom_1p5()
        .px_1p5()
        .rounded(theme::RADIUS_XS)
        .text_step(theme::LABEL)
        .text_color(color(theme::TEXT))
        .child(name)
}
