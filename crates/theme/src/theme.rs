//! A theme that has been read: every value is within its bounds by its type.

use crate::bounded::Bounded;
use crate::color::{Color, Percent, Rgb};
use crate::key::Colors;
use crate::name::{ImageName, ThemeName};
use crate::problem::Rejected;
use crate::read::Reading;

/// Vertical offset of a shadow, in points.
pub(crate) type ShadowY = Bounded<-40, 40>;
/// Blur of a shadow or of a blob, in points.
pub(crate) type Blur = Bounded<0, 60>;
/// Spread of a shadow, in points.
pub(crate) type ShadowSpread = Bounded<-40, 20>;
/// Step of a pattern, in points.
pub(crate) type PatternStep = Bounded<4, 200>;
/// Distance of the horizon to the bottom edge, in points.
pub(crate) type HorizonBottom = Bounded<0, 1_000>;
/// Distance of a blob to its anchor, in points.
pub(crate) type BlobOffset = Bounded<-2_000, 2_000>;
/// Side of a blob, in points.
pub(crate) type BlobSide = Bounded<100, 2_000>;
/// Greatest distance a blob drifts, in points.
pub(crate) type Drift = Bounded<0, 60>;
/// Blobs of a backdrop.
pub(crate) type BlobCount = Bounded<0, 4>;
/// Stops of a blob.
pub(crate) type StopCount = Bounded<3, 3>;
/// Least opacity of the veil over a background image (F502), in percent.
pub(crate) const VEIL_MINIMUM: u8 = 30;

/// A complete theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    /// Name, as its author wrote it.
    pub name: ThemeName,
    /// Colors of the interface.
    pub colors: Colors,
    /// Avatars without a picture and server tiles without an image.
    pub avatars: Tints<Avatar>,
    /// Colors of the folders of servers.
    pub folders: Tints<Rgb>,
    /// Fonts of the titles.
    pub fonts: Fonts,
    /// Shadows and halo.
    pub shadows: Shadows,
    /// Backdrop of the window.
    pub backdrop: Backdrop,
}

impl Theme {
    /// Reads a theme file. If it is refused, all its problems are listed.
    pub fn parse(file: &[u8]) -> Result<Self, Rejected> {
        Reading::new(file).finish()
    }
}

/// One value for each of the five tints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tints<T> {
    /// Coral.
    pub coral: T,
    /// Periwinkle.
    pub periwinkle: T,
    /// Green.
    pub green: T,
    /// Sand.
    pub sand: T,
    /// Violet.
    pub violet: T,
}

impl<T: Copy> Tints<T> {
    /// The five values with their names in the file.
    pub fn named(&self) -> [(&'static str, T); 5] {
        [
            ("coral", self.coral),
            ("periwinkle", self.periwinkle),
            ("green", self.green),
            ("sand", self.sand),
            ("violet", self.violet),
        ]
    }
}

/// Avatar without a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Avatar {
    /// Its background.
    pub fill: Rgb,
    /// Its initials.
    pub ink: Rgb,
}

/// Fonts of the titles; the rest of the text does not change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fonts {
    /// Titles.
    pub title: TitleFont,
    /// Section titles.
    pub section: SectionFont,
}

/// Value chosen by its name in a list.
pub(crate) trait Named: Copy + 'static {
    /// Every choice, with its name.
    const CHOICES: &'static [(&'static str, Self)];
    /// The names alone, in the same order.
    const NAMES: &'static [&'static str];
}

/// Names of the choices, in order.
const fn names<T: Named, const N: usize>() -> [&'static str; N] {
    let mut names = [""; N];
    let mut rank = 0;
    while rank < N {
        names[rank] = T::CHOICES[rank].0;
        rank += 1;
    }
    names
}

/// Font of the titles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleFont {
    /// Geist, the font of the interface.
    Geist,
    /// Geist Mono, fixed width.
    GeistMono,
    /// Instrument Serif.
    InstrumentSerif,
}

impl Named for TitleFont {
    const CHOICES: &'static [(&'static str, Self)] = &[
        ("geist", Self::Geist),
        ("geist_mono", Self::GeistMono),
        ("instrument_serif", Self::InstrumentSerif),
    ];
    const NAMES: &'static [&'static str] = &names::<Self, 3>();
}

/// Font of the section titles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionFont {
    /// Geist, the font of the interface.
    Geist,
    /// Geist Mono, fixed width.
    GeistMono,
}

impl Named for SectionFont {
    const CHOICES: &'static [(&'static str, Self)] =
        &[("geist", Self::Geist), ("geist_mono", Self::GeistMono)];
    const NAMES: &'static [&'static str] = &names::<Self, 2>();
}

/// Shadows; one whose color is at 0 % is not drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shadows {
    /// Under a panel.
    pub panel: Shadow,
    /// Under a card.
    pub card: Shadow,
    /// Under a menu or a modal window.
    pub floating: Shadow,
    /// Halo around who speaks, in the call view.
    pub speaking: Shadow,
}

/// A shadow, in points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shadow {
    /// Color and opacity.
    pub color: Color,
    /// Offset downwards.
    pub y: Bounded<-40, 40>,
    /// Blur.
    pub blur: Bounded<0, 60>,
    /// Spread.
    pub spread: Bounded<-40, 20>,
}

/// Backdrop of the window, over [`crate::ColorKey::Background`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backdrop {
    /// Grain.
    pub grain: Grain,
    /// Grid of thin strokes.
    pub grid: Pattern,
    /// Thin horizontal lines.
    pub lines: Pattern,
    /// Thin horizontal stroke, faded at both ends.
    pub horizon: Horizon,
    /// Color of the edges; absent at 0 %.
    pub vignette: Color,
    /// Blobs of color, four at most.
    pub blobs: Vec<Blob>,
    /// Image, under a veil.
    pub image: Option<BackdropImage>,
}

/// Grain laid on the backdrop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grain {
    /// None.
    None,
    /// That of a light background.
    Light,
    /// That of a dark background.
    Dark,
}

impl Named for Grain {
    const CHOICES: &'static [(&'static str, Self)] = &[
        ("none", Self::None),
        ("light", Self::Light),
        ("dark", Self::Dark),
    ];
    const NAMES: &'static [&'static str] = &names::<Self, 3>();
}

/// Repeated strokes; absent at 0 %.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pattern {
    /// Color of the strokes.
    pub color: Color,
    /// Distance between two strokes, in points.
    pub step: Bounded<4, 200>,
}

/// Horizontal stroke; absent at 0 %.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Horizon {
    /// Color of the stroke.
    pub color: Color,
    /// Distance to the bottom edge, in points.
    pub bottom: Bounded<0, 1_000>,
}

/// Elliptical blob of color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Blob {
    /// Edge or corner of the window it follows.
    pub anchor: Anchor,
    /// Distance to the side of the anchor, or shift to the right from the
    /// center; negative goes outside the window at a side.
    pub x: Bounded<-2_000, 2_000>,
    /// Distance to the top or bottom edge; negative goes outside the window.
    pub y: Bounded<-2_000, 2_000>,
    /// Width.
    pub width: Bounded<100, 2_000>,
    /// Height.
    pub height: Bounded<100, 2_000>,
    /// Opacity of the whole blob, over that of its stops.
    pub opacity: Percent,
    /// Blur; 0 is no blur at all.
    pub blur: Bounded<0, 60>,
    /// Greatest distance of its movement; 0 does not move.
    pub drift: Bounded<0, 60>,
    /// Gradient, from the center to the edge.
    pub stops: Stops,
}

/// What the position of a blob is counted from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// Top left corner.
    TopLeft,
    /// Top right corner.
    TopRight,
    /// Bottom left corner.
    BottomLeft,
    /// Bottom right corner.
    BottomRight,
    /// Middle of the top edge.
    TopCenter,
    /// Middle of the bottom edge.
    BottomCenter,
}

impl Named for Anchor {
    const CHOICES: &'static [(&'static str, Self)] = &[
        ("top_left", Self::TopLeft),
        ("top_right", Self::TopRight),
        ("bottom_left", Self::BottomLeft),
        ("bottom_right", Self::BottomRight),
        ("top_center", Self::TopCenter),
        ("bottom_center", Self::BottomCenter),
    ];
    const NAMES: &'static [&'static str] = &names::<Self, 6>();
}

/// Stop of a gradient.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stop {
    /// Color and opacity.
    pub color: Color,
    /// Place, from the center (0 %) to the edge (100 %).
    pub at: Percent,
}

/// The three stops of a blob, each strictly after the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stops([Stop; 3]);

impl Stops {
    /// The stops, if their places strictly increase.
    pub fn new(stops: [Stop; 3]) -> Option<Self> {
        let [first, middle, last] = &stops;
        (first.at < middle.at && middle.at < last.at).then_some(Self(stops))
    }

    /// The stops, from the center to the edge.
    pub fn get(&self) -> [Stop; 3] {
        self.0
    }
}

/// Background image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackdropImage {
    /// Name of its file, next to that of the theme.
    pub file: ImageName,
    /// Veil over the image, 30 % at least.
    pub veil: Color,
}
