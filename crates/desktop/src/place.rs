//! Where a window was left, to open it there again.

use gpui_kit::*;
use serde::{Deserialize, Serialize};

use crate::state::AppState;

/// Where the main window was left. While maximized, its bounds are those it goes back to.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    /// Its corner, width and height, as the screen it was on counts them.
    pub bounds: [f32; 4],
    pub maximized: bool,
    /// The screen it was on. Two of different scales count from the same corner, so the bounds
    /// alone may be of either.
    pub screen: Option<String>,
}

impl Place {
    /// None while the window fills the screen, which says nothing about where it belongs.
    pub fn of(window: &Window, cx: &App) -> Option<Self> {
        let (bounds, maximized) = match window.window_bounds() {
            WindowBounds::Windowed(bounds) => (bounds, false),
            WindowBounds::Maximized(bounds) => (bounds, true),
            WindowBounds::Fullscreen(_) => return None,
        };
        Some(Self {
            bounds: numbers(bounds),
            maximized,
            screen: window.display(cx).and_then(|display| name(&*display)),
        })
    }
}

pub fn numbers(bounds: Bounds<Pixels>) -> [f32; 4] {
    [
        bounds.origin.x,
        bounds.origin.y,
        bounds.size.width,
        bounds.size.height,
    ]
    .map(f32::from)
}

fn name(display: &dyn PlatformDisplay) -> Option<String> {
    display.uuid().ok().map(|uuid| uuid.to_string())
}

/// A screen, as [`find`] needs to know it.
struct Screen {
    name: Option<String>,
    bounds: Bounds<Pixels>,
}

/// Where a window left at `bounds` opens, and on which screen. None when that screen is gone, or
/// the window could no longer be dragged there. Windows opens a window on the first screen unless
/// it is told of another.
pub fn restored(
    bounds: [f32; 4],
    screen: Option<&str>,
    cx: &App,
) -> Option<(Bounds<Pixels>, DisplayId)> {
    let displays = cx.displays();
    let screens: Vec<Screen> = (displays.iter())
        .map(|display| Screen {
            name: name(&**display),
            bounds: display.bounds(),
        })
        .collect();
    let (index, bounds) = find(bounds, screen, &screens)?;
    Some((bounds, displays[index].id()))
}

fn find(
    [x, y, width, height]: [f32; 4],
    screen: Option<&str>,
    screens: &[Screen],
) -> Option<(usize, Bounds<Pixels>)> {
    let left = Bounds::new(point(px(x), px(y)), size(px(width), px(height)));
    // Its middle says the screen it is on, and its top is what the user drags it by.
    let handle = left.origin + point(left.size.width / 2., px(10.));
    let holds =
        |screen: &Screen| screen.bounds.contains(&left.center()) && screen.bounds.contains(&handle);
    let index = (screens.iter())
        .position(|other| screen.is_some() && other.name.as_deref() == screen && holds(other))
        .or_else(|| screens.iter().position(holds))?;
    let room = screens[index].bounds.size;
    Some((index, Bounds::new(left.origin, left.size.min(&room))))
}

/// Writes where the windows are. Only worth a line in the log when it cannot: at worst a window
/// opens in its first place.
pub fn save(cx: &App) {
    if let Err(error) = AppState::get(cx).config.save() {
        tracing::warn!("cannot save where the windows were left: {error:#}");
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Bounds, point, px, size};

    use super::{Screen, find, numbers};

    fn screen(name: &str, x: f32, width: f32) -> Screen {
        Screen {
            name: Some(name.into()),
            bounds: Bounds::new(point(px(x), px(0.)), size(px(width), px(1080.))),
        }
    }

    #[test]
    fn a_window_opens_where_it_was_left_while_its_screen_is_there() {
        let both = [screen("a", 0., 1920.), screen("b", 1920., 1920.)];
        let left = [2100., 80., 1320., 860.];
        let (index, bounds) = find(left, Some("b"), &both).unwrap();
        assert_eq!((index, numbers(bounds)), (1, left));
        // The second screen was unplugged.
        assert!(find(left, Some("b"), &both[..1]).is_none());
        // Its top is out of reach, though its middle is not.
        assert!(find([100., -300., 1320., 860.], Some("a"), &both).is_none());
    }

    #[test]
    fn the_name_of_the_screen_tells_apart_two_that_overlap() {
        // The second is scaled: its corner, counted in its own pixels, falls inside the first.
        let both = [screen("a", 0., 1920.), screen("b", 1280., 1707.)];
        let left = [1300., 40., 600., 700.];
        assert_eq!(find(left, Some("b"), &both).unwrap().0, 1);
        assert_eq!(find(left, Some("a"), &both).unwrap().0, 0);
        // A screen that is gone, or was never known, leaves the first that holds it.
        assert_eq!(find(left, Some("c"), &both).unwrap().0, 0);
        assert_eq!(find(left, None, &both).unwrap().0, 0);
    }

    #[test]
    fn a_window_larger_than_the_screen_shrinks_to_it() {
        let small = [screen("a", 0., 1280.)];
        let (_, bounds) = find([-100., 0., 1400., 1200.], None, &small).unwrap();
        assert_eq!(bounds.size, size(px(1280.), px(1080.)));
    }
}
