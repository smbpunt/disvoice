//! Texte d'un message Disvoice, en fonctions pures, sans entrée/sortie.
//!
//! Le serveur garde et envoie le texte tel qu'il a été écrit : la mise en
//! forme n'est qu'un affichage, décidé à partir du texte. Ce crate est le
//! seul endroit où vivent les règles de texte de la V1.5 :
//!
//! - [`parse`] analyse la mise en forme (F190 à F194) et les liens (F201,
//!   F202) ; [`plain`] rend le même type pour un canal sans mise en forme
//!   (F200) : texte brut et liens ;
//! - [`code_ranges`] donne les plages de code, où les mentions ne sont pas
//!   actives (F198) ;
//! - [`excerpt`] et [`search_excerpt`] rendent l'extrait sur une ligne d'un
//!   message (F193, F222) ;
//! - [`fold`], [`words`], [`Query`], [`matches`] et [`index_text`] portent la
//!   règle de recherche (F221).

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
