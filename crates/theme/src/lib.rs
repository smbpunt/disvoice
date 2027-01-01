//! Disvoice themes, as pure functions with no input/output.
//!
//! A theme is a TOML file of values (F499): colors, shadows, fonts taken
//! from a list, backdrop. This crate is the only place that says whether a
//! theme is valid, for the client that imports it and for the server that
//! receives it from a client it does not trust:
//!
//! - [`Theme::parse`] reads a file and lists **all** its problems, each with
//!   its line (F500); [`Reading`] does the same in two steps, for who has the
//!   background image at hand;
//! - [`Theme::contrast_warnings`] gives the texts that are hard to read
//!   (F501);
//! - [`Theme::role_colors`] gives the colors of the roles, readable on this
//!   theme (F617);
//! - [`check_image_weight`], [`check_image_pixels`] and [`prepared_size`]
//!   carry the bounds of the background image (F502), which is never decoded
//!   here;
//! - [`BuiltIn`] gives the five themes of Disvoice, read by the same code
//!   (F493);
//! - [`format_outline`] lists the keys of the format and their bounds.
//!
//! Whatever the bytes given, reading them neither panics nor takes unbounded
//! time or memory: the weight and the nesting are checked before the TOML
//! parser sees anything.

#![warn(missing_docs)]

mod bounded;
mod built_in;
mod color;
mod contrast;
mod image;
mod key;
mod name;
mod oklch;
mod problem;
mod read;
mod scan;
mod schema;
mod theme;

pub use bounded::Bounded;
pub use built_in::BuiltIn;
pub use color::{Color, Percent, Rgb};
pub use contrast::{ContrastWarning, ImageTones, RoleColors};
pub use image::{
    ImageProblem, MAX_IMAGE_BYTES, MAX_IMAGE_PIXELS, MAX_PREPARED_BYTES, MAX_PREPARED_PIXELS,
    MAX_PREPARED_SIDE, check_image_pixels, check_image_weight, prepared_size,
};
pub use key::{ColorKey, Colors};
pub use name::{ImageName, ThemeName};
pub use problem::{MAX_PROBLEMS, Problem, ProblemKind, Rejected, ValueType};
pub use read::{MAX_THEME_BYTES, Reading};
pub use schema::{FORMAT, format_outline};
pub use theme::{
    Anchor, Avatar, Backdrop, BackdropImage, Blob, Fonts, Grain, Horizon, Pattern, SectionFont,
    Shadow, Shadows, Stop, Stops, Theme, Tints, TitleFont,
};
