//! `[link_previews]` section, optional (F398, F399): previews enabled, and
//! both lists empty, when absent. A domain is written as an admin types it
//! (`Example.COM`, `bücher.example`, `evil.example.`) and kept in the form
//! the server compares; an entry that is not a domain, a domain twice in a
//! list, or more than 100 domains is refused, located.

use disvoice_protocol::{FeatureState, MAX_PREVIEW_DOMAINS, PreviewDomains};
use toml_edit::Item;

use super::super::vocabulary as word;
use super::{Fields, ParseError, switch};
use crate::link_preview::domains::{DomainLists, parse_domain};

/// Reads `[link_previews]`: the state, then the two lists.
pub(super) fn link_previews(root: &Fields) -> Result<(FeatureState, DomainLists), ParseError> {
    let Some(table) = root.optional_table(word::LINK_PREVIEWS)? else {
        return Ok((FeatureState::Enabled, DomainLists::default()));
    };
    let fields = Fields::new(root.text(), table, word::LINK_PREVIEWS_KEYS)?;
    let state = switch(&fields, word::ENABLED)?;
    let domains = DomainLists {
        allowed: list(&fields, word::ALLOWED_DOMAINS)?,
        blocked: list(&fields, word::BLOCKED_DOMAINS)?,
    };
    Ok((state, domains))
}

fn list(fields: &Fields, key: &'static str) -> Result<PreviewDomains, ParseError> {
    let domains = fields.optional(key, domains)?;
    Ok(domains.unwrap_or_default())
}

/// A list of domains, each normalized; the reason names the entry refused.
fn domains(item: &Item) -> Result<PreviewDomains, String> {
    let array = item.as_array().ok_or("liste de domaines attendue")?;
    if array.len() > MAX_PREVIEW_DOMAINS {
        return Err(format!("{MAX_PREVIEW_DOMAINS} domaines au plus"));
    }
    let mut domains = Vec::with_capacity(array.len());
    for value in array {
        let text = value.as_str().ok_or("domaine attendu entre guillemets")?;
        let domain = parse_domain(text).map_err(|_| format!("domaine invalide : « {text} »"))?;
        if domains.contains(&domain) {
            return Err(format!("domaine en double : « {} »", domain.as_str()));
        }
        domains.push(domain);
    }
    PreviewDomains::new(domains).map_err(|error| error.to_string())
}
