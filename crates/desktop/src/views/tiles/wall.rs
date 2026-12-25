//! The wall: covers laid out in lines of a known height, of which only those in sight are built.

use super::*;

/// Tiles shown together have the same shape.
pub(super) fn shape_of(tiles: &[Tile]) -> Shape {
    tiles.first().map_or(Shape::Portrait, |tile| tile.shape)
}

/// Width of the picture in a row of a list.
pub(super) fn row_picture(shape: Shape) -> Pixels {
    match shape {
        Shape::Portrait | Shape::Poster => LIST_COVER,
        other => other.row_width(),
    }
}

pub(super) fn row_height(shape: Shape) -> Pixels {
    let picture = shape.height(row_picture(shape));
    picture.max(ROW_TEXT) + ROW_PADDING * 2. + theme::HAIRLINE
}

/// Tiles under a title of their own, in a [`wall`].
pub struct Group {
    /// None where the title of the page says it already.
    pub title: Option<SharedString>,
    pub tiles: Vec<Tile>,
}

impl Group {
    pub fn untitled(tiles: Vec<Tile>) -> Self {
        Self { title: None, tiles }
    }
}

impl Tile {
    /// The tile is shown among the games of a collection, so its menu changes their order and tiers.
    pub fn in_collection(mut self, collection: i64) -> Self {
        self.menu = self.menu.in_collection(collection);
        self
    }
}

/// What takes the width of a [`wall`], one under the other.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Line {
    Head,
    /// The title of a group and how many tiles it has.
    Title(SharedString, usize),
    /// The names of the columns, for the tile that tells which they are.
    Columns(usize),
    Cards(Range<usize>),
    Row(usize),
    /// The last, with nothing in it. The list measures one line apart from those on screen, and this
    /// one costs nothing.
    End,
}

/// A frame only keeps art for visible cells. A scroll changes their positions,
/// but does not change the ordering key or start a transition.
#[derive(Clone)]
pub(super) struct Cell {
    origin: Point<Pixels>,
    width: Pixels,
    tile: Tile,
}

#[derive(Default)]
pub(super) struct Previous {
    signature: Option<u64>,
    offset: Pixels,
    visible: HashMap<ElementId, Cell>,
    leaving: HashMap<ElementId, Cell>,
    start: Option<Instant>,
}

pub(super) struct WallLayout<'a> {
    tiles: &'a [Tile],
    lines: &'a [(Line, Pixels)],
    heights: &'a [Size<Pixels>],
    columns: Columns,
    grid: bool,
}

pub(super) struct Reflow {
    before: HashMap<ElementId, Cell>,
    after: HashMap<ElementId, Cell>,
    t: f32,
    still: bool,
}

impl WallLayout<'_> {
    fn reflow(&self, scroll: &VirtualListScrollHandle, w: &mut Window, cx: &mut App) -> Reflow {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        self.grid.hash(&mut hash);
        for tile in self.tiles {
            tile.key.hash(&mut hash);
        }
        let signature = hash.finish();
        let memory = w.use_keyed_state("wall-motion", cx, |_, _| Previous::default());
        let duration = motion::duration(cx, motion::MEDIUM);
        let still = cx.reduce_motion();
        let viewport = w.viewport_size().height - crate::shell::TITLE_BAR_HEIGHT;
        memory.update(cx, |state, _| {
            let changed = state
                .signature
                .replace(signature)
                .is_some_and(|key| key != signature);
            let mut offset = scroll.offset().y;
            if changed
                && offset < px(0.)
                && let Some(anchor) = state
                    .visible
                    .values()
                    .filter(|c| c.origin.y >= px(0.))
                    .min_by_key(|c| (c.origin.y, c.origin.x))
            {
                let mut y = px(0.);
                for ((line, _), height) in self.lines.iter().zip(self.heights) {
                    if indices(line).any(|i| self.tiles[i].key == anchor.tile.key) {
                        offset = (anchor.origin.y - y).min(px(0.));
                        scroll.set_offset(point(px(0.), offset));
                        break;
                    }
                    y += height.height;
                }
            }
            if !changed && state.offset != offset {
                // The user took control of the viewport.
                state.start = None;
            }
            state.offset = offset;
            if changed {
                if let Some(then) = state.start
                    && !duration.is_zero()
                    && !still
                {
                    let t = motion::ease(then.elapsed().as_secs_f32() / duration.as_secs_f32());
                    for (id, cell) in &mut state.visible {
                        if let Some(old) = state.leaving.get(id) {
                            cell.origin = old.origin + (cell.origin - old.origin) * t;
                            cell.width = old.width + (cell.width - old.width) * t;
                        }
                    }
                }
                state.leaving = std::mem::take(&mut state.visible);
                state.start = Some(Instant::now());
            }
            let elapsed = state.start.map(|start| start.elapsed()).unwrap_or(duration);
            let t = if elapsed >= duration {
                state.leaving.clear();
                state.start = None;
                1.
            } else {
                w.request_animation_frame();
                motion::ease(elapsed.as_secs_f32() / duration.as_secs_f32())
            };
            state.visible.clear();
            let mut y = offset;
            for ((line, _), height) in self.lines.iter().zip(self.heights) {
                if y > viewport {
                    break;
                }
                if y + height.height >= px(0.) {
                    for (column, i) in indices(line).enumerate() {
                        let tile = &self.tiles[i];
                        let (origin, width) = if self.grid {
                            (
                                point(PAGE_PADDING + self.columns.left(column), y),
                                self.columns.width,
                            )
                        } else {
                            let width = row_picture(tile.shape);
                            (
                                point(
                                    PAGE_PADDING + px(12.),
                                    y + (row_height(tile.shape) - tile.shape.height(width)) / 2.,
                                ),
                                width,
                            )
                        };
                        state.visible.insert(
                            tile.key.clone(),
                            Cell {
                                origin,
                                width,
                                tile: tile.clone(),
                            },
                        );
                    }
                }
                y += height.height;
            }
            Reflow {
                t,
                still,
                before: state.leaving.clone(),
                after: if t < 1. {
                    state.visible.clone()
                } else {
                    HashMap::new()
                },
            }
        })
    }
}

pub(super) fn indices(line: &Line) -> Range<usize> {
    match line {
        Line::Cards(range) => range.clone(),
        Line::Row(i) => *i..*i + 1,
        _ => 0..0,
    }
}

impl Reflow {
    fn place(&self, tile: &Tile, element: impl IntoElement) -> AnyElement {
        let Some(now) = self.after.get(&tile.key) else {
            return element.into_any_element();
        };
        let mut frame = div().relative().flex_none();
        if let Some(from) = self.before.get(&tile.key)
            && !self.still
            && from.width == now.width
        {
            let delta = (from.origin - now.origin) * (1. - self.t);
            frame = frame.left(delta.x).top(delta.y);
        } else {
            frame = frame.opacity(self.t);
            if !self.still && !self.before.contains_key(&tile.key) {
                let pulse = 4. * self.t * (1. - self.t);
                frame = frame
                    .top(px(6.) * (1. - self.t))
                    .rounded(theme::RADIUS)
                    .bg(color(theme::PRIMARY).opacity(pulse * 0.12));
            }
        }
        frame
            .when(now.width == row_picture(tile.shape), |el| el.w_full())
            .child(element)
            .into_any_element()
    }

    fn ghosts(&self, cx: &mut App) -> Vec<Div> {
        self.before
            .iter()
            .filter_map(|(id, from)| {
                let next = self.after.get(id);
                if next.is_some_and(|to| to.width == from.width || self.still) {
                    return None;
                }
                let mut origin = from.origin;
                let mut width = from.width;
                if let Some(to) = next {
                    origin += (to.origin - origin) * self.t;
                    width += (to.width - width) * self.t;
                } else if !self.still {
                    origin.y -= px(5.) * self.t;
                }
                let tile = &from.tile;
                let art = artwork(
                    &tile.title,
                    tile.cover_url.as_deref(),
                    tile.cover_explicit,
                    tile.shape,
                    from.width,
                    cx,
                );
                Some(
                    div()
                        .absolute()
                        .left(origin.x)
                        .top(origin.y)
                        .opacity(1. - self.t)
                        .child(art.w(width).h(tile.shape.height(width))),
                )
            })
            .collect()
    }
}

/// The lines of groups with as many tiles each, where the tiles are numbered through all of them.
/// Each comes with the space to leave under it. Without `columns` they are a list.
pub(super) fn lines(
    groups: &[(Option<SharedString>, usize)],
    columns: Option<usize>,
) -> Vec<(Line, Pixels)> {
    let mut lines = Vec::new();
    let mut start = 0;
    for (title, count) in groups {
        let end = start + count;
        if let Some(title) = title {
            lines.push((Line::Title(title.clone(), *count), TITLE_GAP));
        }
        match columns {
            Some(columns) => lines.extend((start..end).step_by(columns).map(|first| {
                let cards = first..(first + columns).min(end);
                (Line::Cards(cards), WALL_LINE_GAP)
            })),
            None => {
                lines.push((Line::Columns(start), px(0.)));
                lines.extend((start..end).map(|index| (Line::Row(index), ROW_GAP)));
            }
        }
        if let Some((_, gap)) = lines.last_mut() {
            *gap = GROUP_GAP;
        }
        start = end;
    }
    lines.push((Line::End, px(0.)));
    lines
}

/// What a [`wall`] has over its covers, which scrolls with them.
pub struct Head<V> {
    pub query: SharedString,
    pub height: Pixels,
    /// To the covers.
    pub gap: Pixels,
    #[allow(clippy::type_complexity)]
    pub draw: Box<dyn Fn(&mut V, &mut Context<V>) -> AnyElement>,
}

/// How the covers of a [`wall`] stand side by side.
#[derive(Clone, Copy)]
pub(super) struct Columns {
    pub(super) count: usize,
    /// Of each cover, in whole pixels.
    pub(super) width: Pixels,
    room: Pixels,
}

impl Columns {
    /// Where a column begins. What the whole width of the covers leaves over goes between them, a
    /// pixel here and there, so that the last ends where the head of the wall does.
    pub(super) fn left(self, column: usize) -> Pixels {
        match self.count {
            0 | 1 => px(0.),
            count => ((self.room - self.width) * (column as f32 / (count - 1) as f32)).round(),
        }
    }

    /// From the end of the column before, to where one begins.
    pub(super) fn gap(self, column: usize) -> Pixels {
        match column {
            0 => px(0.),
            _ => self.left(column) - self.left(column - 1) - self.width,
        }
    }
}

/// How many covers of a [`wall`] fit side by side, and how wide. They grow with the window, so that
/// a large screen shows larger ones and not only more.
pub(super) fn wall_columns(window: &Window) -> Columns {
    let room = window.viewport_size().width - PAGE_PADDING * 2.;
    let narrowest = (room * 0.105).clamp(px(128.), px(168.));
    let columns = ((room + WALL_GAP) / (narrowest + WALL_GAP)).floor().max(1.);
    let width = (room + WALL_GAP) / columns - WALL_GAP;
    Columns {
        count: columns as usize,
        width: width.floor(),
        room,
    }
}

/// The covers of a [`wall`] while they load.
pub fn waiting_wall(shape: Shape, window: &Window) -> Div {
    let columns = wall_columns(window);
    let width = columns.width;
    let height = shape.height(width);
    v_flex().gap(WALL_LINE_GAP).children((0..4).map(|_| {
        h_flex().children((0..columns.count).map(|column| {
            v_flex()
                .flex_none()
                .ml(columns.gap(column))
                .gap(WALL_NOTE_GAP)
                .child(placeholder().w(width).h(height).rounded(theme::RADIUS))
                .child(waiting_text(CARD_DETAILS, width * 0.5, px(10.)))
        }))
    }))
}

/// Groups of tiles, however many: only those in sight are built. It takes the whole window, with the
/// covers side by side and almost nothing between them: a name only shows under the pointer. What is
/// over them scrolls away with them. `view` is the screen it is on.
pub fn wall<V: Render>(
    view: Entity<V>,
    head: Head<V>,
    groups: Vec<Group>,
    scroll: &VirtualListScrollHandle,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let counts: Vec<_> = (groups.iter())
        .map(|group| (group.title.clone(), group.tiles.len()))
        .collect();
    let tiles: Vec<Tile> = groups.into_iter().flat_map(|group| group.tiles).collect();
    let shape = shape_of(&tiles);
    let columns = wall_columns(window);
    let width = columns.width;
    let is_grid = AppState::get(cx).config.layout == Layout::Grid;
    let mut lines = lines(&counts, is_grid.then_some(columns.count));
    lines.insert(0, (Line::Head, head.gap));
    let heights = lines.iter().map(|(line, gap)| {
        let height = match line {
            Line::Head => head.height,
            Line::Title(..) => theme::SUBHEADING.line,
            Line::Columns(_) => LIST_HEADING,
            Line::Cards(_) => shape.height(width) + WALL_NOTE_GAP + CARD_DETAILS,
            Line::Row(_) => row_height(shape),
            Line::End => px(0.),
        };
        // The list gives every line the width there is.
        size(px(0.), height + *gap)
    });
    let heights = Rc::new(heights.collect::<Vec<_>>());
    let layout = WallLayout {
        tiles: &tiles,
        lines: &lines,
        heights: &heights,
        columns,
        grid: is_grid,
    };
    let flow = layout.reflow(scroll, window, cx);
    let ghosts = flow.ghosts(cx);
    let end = lines.len() - 1;
    let list = v_virtual_list(view, "tiles", heights, move |view, range, _, cx| {
        (lines[range].iter())
            .map(|(line, _)| {
                let frame = div().w_full().px(PAGE_PADDING);
                match line {
                    Line::Head => frame.child((head.draw)(view, cx)),
                    Line::Title(title, count) => {
                        frame.child(group_heading(None, title.clone(), *count))
                    }
                    Line::Columns(first) => frame.child(list_heading(&tiles[*first].details)),
                    Line::Cards(range) => {
                        let cards: Vec<_> = (tiles[range.clone()].iter())
                            .enumerate()
                            .map(|(column, tile)| {
                                let cover = bare_cover(tile.clone(), width, &head.query, cx);
                                div()
                                    .flex_none()
                                    .ml(columns.gap(column))
                                    .child(flow.place(tile, cover))
                            })
                            .collect();
                        frame.child(h_flex().items_start().children(cards))
                    }
                    Line::Row(index) => frame.child(
                        flow.place(&tiles[*index], row(tiles[*index].clone(), &head.query, cx)),
                    ),
                    Line::End => frame,
                }
            })
            .collect()
    })
    .with_item_to_measure_index(end)
    .track_scroll(scroll);
    div()
        .relative()
        .size_full()
        .overflow_hidden()
        .child(list)
        .children(ghosts)
        .vertical_scrollbar(scroll)
}

/// A line of text of `height` while it loads: a block of `width`, as tall as `text` is.
pub(super) fn waiting_text(height: Pixels, width: Pixels, text: Pixels) -> Div {
    h_flex().h(height).child(placeholder().w(width).h(text))
}
