//! `[link_previews]` block (F398, F399, F400): always written, its comment
//! saying which sites the server contacts.

use disvoice_protocol::{FeatureState, PreviewDomains};
use toml_edit::{Array, Table, Value};

use super::super::vocabulary as word;
use super::blocks::{Style, header_decor, set_field, write_switches};
use super::comments;
use crate::link_preview::domains::DomainLists;

/// `[link_previews]` block.
pub(crate) fn previews_table(state: FeatureState, domains: &DomainLists, style: Style) -> Table {
    let mut table = Table::new();
    header_decor(&mut table, comments::LINK_PREVIEWS, style);
    apply_previews(&mut table, state, style);
    apply_preview_domains(&mut table, domains, style);
    table
}

/// `enabled` of `[link_previews]`, always written.
pub(crate) fn apply_previews(table: &mut Table, state: FeatureState, style: Style) {
    let part = [(word::ENABLED, state, comments::PREVIEWS_ENABLED)];
    write_switches(table, part, style);
}

/// Both lists of `[link_previews]`, always written, empty included.
pub(crate) fn apply_preview_domains(table: &mut Table, domains: &DomainLists, style: Style) {
    let allowed = domains_value(&domains.allowed);
    set_field(
        table,
        word::ALLOWED_DOMAINS,
        allowed,
        comments::ALLOWED_DOMAINS,
        style,
    );
    let blocked = domains_value(&domains.blocked);
    set_field(
        table,
        word::BLOCKED_DOMAINS,
        blocked,
        comments::BLOCKED_DOMAINS,
        style,
    );
}

/// A list of domains, on one line.
fn domains_value(domains: &PreviewDomains) -> Value {
    let array: Array = domains.as_slice().iter().map(|d| d.as_str()).collect();
    Value::Array(array)
}
