//! The flight of a cover from the wall to the page it opens, and back.

use super::*;

#[derive(Clone)]
pub(super) struct Launch {
    opens: Opens,
    pub(super) source: crate::menu::Measured,
    url: Option<String>,
}

pub(super) struct Flight {
    id: i64,
    from: Bounds<Pixels>,
    screen: Size<Pixels>,
    url: String,
    route: crate::nav::Route,
}

impl Global for Flight {}

impl Launch {
    pub(super) fn new(tile: &Tile, cx: &App) -> Self {
        let url = tile
            .cover_url
            .clone()
            .filter(|_| !tile.cover_explicit && !cx.reduce_motion());
        Self {
            opens: tile.opens.clone(),
            source: Rc::default(),
            url,
        }
    }
    pub(super) fn open(&self, w: &mut Window, cx: &mut App) {
        if cx.has_global::<Flight>() {
            cx.remove_global::<Flight>();
        }
        if let (Opens::Game(id), Some(url)) = (&self.opens, &self.url) {
            cx.set_global(Flight {
                id: *id,
                from: self.source.get(),
                screen: w.viewport_size(),
                route: AppState::get(cx).route,
                url: url.clone(),
            });
        }
        self.opens.open(w, cx);
    }
}

/// Keep the source image independent of both pages, even when the virtual
/// row has already been released. Only travel between the originating pair.
pub fn flight(old: Option<crate::nav::Route>, t: f32, w: &Window, cx: &mut App) -> Option<Div> {
    use crate::{
        images::{ImageSize, cached_scan},
        nav::Route,
    };
    let old = old?;
    let page = AppState::get(cx).route;
    let flight = cx.try_global::<Flight>()?;
    let game = |r| matches!(r,Route::Game(id)|Route::Wished(id) if id==flight.id);
    let forward = game(page) && old == flight.route;
    if !(forward || game(old) && page == flight.route)
        || cx.reduce_motion()
        || w.viewport_size() != flight.screen
    {
        return None;
    }
    let rect = flight.from;
    if rect.size.width <= px(0.) {
        return None;
    }
    let url = flight.url.clone();
    let height = crate::views::game_page::banner::height(w, cx);
    let target = point(
        (w.viewport_size().width - rect.size.width) / 2.,
        (height - rect.size.height) / 2.,
    );
    let start = rect.origin - point(px(0.), crate::shell::TITLE_BAR_HEIGHT);
    let u = if forward { t } else { 1. - t };
    let pos = start + (target - start) * u;
    let scale = 1. + (height / rect.size.height - 1.) * u;
    let art = [ImageSize::Cover, ImageSize::Large, ImageSize::Thumb]
        .into_iter()
        .find_map(|size| cached_scan(&url, size, cx))?;
    let opacity = if forward {
        1. - u * u
    } else {
        4. * t * (1. - t)
    };
    Some(
        div()
            .absolute()
            .left(pos.x + rect.size.width * ((1. - scale) / 2.))
            .top(pos.y + rect.size.height * ((1. - scale) / 2.))
            .w(rect.size.width * scale)
            .h(rect.size.height * scale)
            .opacity(opacity)
            .child(
                img(art)
                    .size_full()
                    .rounded(theme::RADIUS)
                    .object_fit(ObjectFit::Contain),
            ),
    )
}
