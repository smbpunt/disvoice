//! Text of a Disvoice message, as pure functions with no input/output.
//!
//! The server stores and sends the text exactly as written: formatting is
//! only a display, decided from the text. This crate is the only place
//! where the V1.5 text rules live:
//!
//! - [`parse`] parses the formatting (F190 to F194) and the links (F201,
//!   F202); [`plain`] renders the same type for a channel without
//!   formatting (F200): plain text and links;
//! - [`code_ranges`] gives the code ranges, where mentions are not
//!   active (F198);
//! - [`excerpt`] and [`search_excerpt`] render the one-line excerpt of a
//!   message (F193, F222);
//! - [`fold`], [`words`], [`Query`], [`matches`] and [`index_text`] carry
//!   the search rule (F221).

#![warn(missing_docs)]

mod blocks;
mod document;
mod excerpt;
mod fold;
mod inline;
mod links;
mod plain;
mod search;
mod split;

pub use blocks::{code_ranges, parse};
pub use document::{Block, Document, Line, NumberedItem, Piece, Span, Style};
pub use excerpt::{Excerpt, Segment, SegmentKind, excerpt, search_excerpt};
pub use fold::{fold, words};
pub use plain::plain;
pub use search::{Query, index_text, matches};
