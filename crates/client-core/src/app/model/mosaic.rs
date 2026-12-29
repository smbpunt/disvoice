//! Where the videos go in the call view (F459, F462, F481), pure geometry:
//! the small row at the top, then the watched shares, all the same size or
//! one large and the others small, and the place of my own share beside
//! them. The interface gives the room it has and draws what comes out; the
//! same rule holds in a narrow window, where the small ones go under the
//! large one instead of beside it.

/// What there is to place under the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MosaicShape {
    /// Videos watched in the call view, in the order they were added.
    pub shares: usize,
    /// Rank of the one shown large; the only one always is.
    pub large: Option<usize>,
    /// My own share is shown (F459): small beside the others, which it does
    /// not count among, or in their place when I watch none.
    pub mine: bool,
}

/// Lengths of the interface, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MosaicSizes {
    /// Height of the row of the webcams at the top (F481); `None`: nobody in
    /// it, and neither its place nor the gap under it are kept.
    pub row: Option<f32>,
    /// Room between two tiles.
    pub gap: f32,
    /// Least width of a small tile, as long as it leaves most of the room to
    /// the others.
    pub small_min: f32,
    /// Greatest width of a small tile.
    pub small_max: f32,
}

/// Rectangle of a tile, in points from the top left corner of the room.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileRect {
    /// From the left edge.
    pub left: f32,
    /// From the top edge.
    pub top: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

/// Every rectangle of the call view.
#[derive(Debug, Clone, PartialEq)]
pub struct MosaicLayout {
    /// The row at the top, over the whole width, if there is one.
    pub row: Option<TileRect>,
    /// The watched videos, in the order of [`MosaicShape::shares`].
    pub shares: Vec<TileRect>,
    /// My own share.
    pub mine: Option<TileRect>,
}

/// Shape of most screens: that of the small tiles, and what tells which
/// arrangement shows the pictures the largest.
const SCREEN: f32 = 16.0 / 9.0;
/// Part of the room given to the small tiles.
const SMALL_PART: f32 = 0.25;
/// Never more than this part, even under their least width.
const SMALL_MOST: f32 = 1.0 / 3.0;

/// Places the row and the tiles in a room of `room` (width, height) points.
/// No rectangle leaves the room nor overlaps another. A picture keeps its
/// proportions inside its tile, whatever its shape: the tile takes all the
/// room it can.
pub fn mosaic_layout(room: (f32, f32), shape: MosaicShape, sizes: MosaicSizes) -> MosaicLayout {
    let room = TileRect::new(0.0, 0.0, room.0, room.1);
    let row = sizes.row.map(|height| room.top_part(height));
    let taken = row.map_or(0.0, |row| row.height + sizes.gap);
    let (shares, mine) = mosaic_tiles(room.below(taken), shape, sizes);
    MosaicLayout { row, shares, mine }
}

/// Same without the row, in this part of the room: the shares, then mine. For
/// the call view of someone who watches a video (F535).
pub fn mosaic_tiles(
    stage: TileRect,
    shape: MosaicShape,
    sizes: MosaicSizes,
) -> (Vec<TileRect>, Option<TileRect>) {
    let arranged = Arranged::of(shape);
    let (main, small) = split(stage, arranged, sizes);
    let mut main = grid(main, arranged.main, sizes.gap).0.into_iter();
    let mut small = small.into_iter();
    let shares = (0..shape.shares).filter_map(|rank| {
        if arranged.large.is_none_or(|large| large == rank) {
            main.next()
        } else {
            small.next()
        }
    });
    let shares = shares.collect();
    let mine = shape.mine.then(|| small.next().or_else(|| main.next()));
    (shares, mine.flatten())
}

/// How many tiles share the main part, and how many are small.
#[derive(Debug, Clone, Copy)]
struct Arranged {
    /// The large one among several shares; `None`, they are all in the main
    /// part.
    large: Option<usize>,
    main: usize,
    small: usize,
}

impl Arranged {
    fn of(shape: MosaicShape) -> Self {
        let several = shape.shares > 1;
        let large = shape.large.filter(|rank| several && *rank < shape.shares);
        let mine = usize::from(shape.mine);
        let (main, small) = match (shape.shares, large) {
            (0, _) => (mine, 0),
            (shares, Some(_)) => (1, shares - 1 + mine),
            (shares, None) => (shares, mine),
        };
        Self { large, main, small }
    }
}

/// The main part and the small tiles, beside it or under it: whichever shows
/// the main pictures the largest.
fn split(stage: TileRect, arranged: Arranged, sizes: MosaicSizes) -> (TileRect, Vec<TileRect>) {
    if arranged.small == 0 {
        return (stage, Vec::new());
    }
    let shown = |part: &(TileRect, Vec<TileRect>)| grid(part.0, arranged.main, sizes.gap).1;
    let beside = beside(stage, arranged.small, sizes);
    let under = under(stage, arranged.small, sizes);
    if shown(&under) > shown(&beside) {
        under
    } else {
        beside
    }
}

/// Small tiles in a column at the right.
fn beside(stage: TileRect, count: usize, sizes: MosaicSizes) -> (TileRect, Vec<TileRect>) {
    let gaps = sizes.gap * (count as f32 - 1.0);
    let highest = (stage.height - gaps) / count as f32;
    let most = (stage.width - sizes.gap) * SMALL_MOST;
    let width = wished(stage, sizes).min(most).min(highest * SCREEN);
    let width = width.max(0.0);
    let height = width / SCREEN;
    let main = TileRect {
        width: (stage.width - width - sizes.gap).max(0.0),
        ..stage
    };
    let left = stage.left + stage.width - width;
    let top = stage.top + (stage.height - gaps - height * count as f32) / 2.0;
    let step = height + sizes.gap;
    let small = (0..count).map(|rank| TileRect::new(left, top + step * rank as f32, width, height));
    (main, small.collect())
}

/// Small tiles in a line at the bottom.
fn under(stage: TileRect, count: usize, sizes: MosaicSizes) -> (TileRect, Vec<TileRect>) {
    let gaps = sizes.gap * (count as f32 - 1.0);
    let widest = (stage.width - gaps) / count as f32;
    let highest = (stage.height - sizes.gap) * SMALL_MOST;
    let width = wished(stage, sizes).min(widest).min(highest * SCREEN);
    let width = width.max(0.0);
    let height = width / SCREEN;
    let main = TileRect {
        height: (stage.height - height - sizes.gap).max(0.0),
        ..stage
    };
    let left = stage.left + (stage.width - gaps - width * count as f32) / 2.0;
    let top = stage.top + stage.height - height;
    let step = width + sizes.gap;
    let small = (0..count).map(|rank| TileRect::new(left + step * rank as f32, top, width, height));
    (main, small.collect())
}

/// Width of a small tile where nothing is short.
fn wished(stage: TileRect, sizes: MosaicSizes) -> f32 {
    let part = stage.width * SMALL_PART;
    part.max(sizes.small_min).min(sizes.small_max)
}

/// `count` tiles of the same size filling `part`, the last line centred, in
/// as many columns as shows their pictures the largest; and the width of
/// such a picture.
fn grid(part: TileRect, count: usize, gap: f32) -> (Vec<TileRect>, f32) {
    let mut best = (Vec::new(), -1.0);
    for columns in 1..=count {
        let lines = count.div_ceil(columns);
        let width = ((part.width - gap * (columns as f32 - 1.0)) / columns as f32).max(0.0);
        let height = ((part.height - gap * (lines as f32 - 1.0)) / lines as f32).max(0.0);
        let picture = width.min(height * SCREEN);
        if picture > best.1 {
            best = (cells(part, (width, height), (count, columns), gap), picture);
        }
    }
    best
}

fn cells(
    part: TileRect,
    (width, height): (f32, f32),
    (count, columns): (usize, usize),
    gap: f32,
) -> Vec<TileRect> {
    let cell = |rank: usize| {
        let (line, column) = (rank / columns, rank % columns);
        let filled = (count - line * columns).min(columns) as f32;
        let taken = width * filled + gap * (filled - 1.0);
        let left = part.left + (part.width - taken) / 2.0;
        TileRect {
            left: left + (width + gap) * column as f32,
            top: part.top + (height + gap) * line as f32,
            width,
            height,
        }
    };
    (0..count).map(cell).collect()
}

impl TileRect {
    fn new(left: f32, top: f32, width: f32, height: f32) -> Self {
        Self {
            left,
            top,
            width: width.max(0.0),
            height: height.max(0.0),
        }
    }

    fn top_part(self, height: f32) -> Self {
        Self {
            height: height.clamp(0.0, self.height),
            ..self
        }
    }

    /// What is left under `height`.
    fn below(self, height: f32) -> Self {
        let height = height.min(self.height);
        Self {
            top: self.top + height,
            height: self.height - height,
            ..self
        }
    }
}

#[cfg(test)]
mod tests;
