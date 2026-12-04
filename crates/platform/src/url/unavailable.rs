//! Liens d'un système sans implémentation (F129) : pas de schéma, chaque
//! lancement est une première instance ; le lien collé reste possible.

use std::path::Path;

use super::{Instance, Received, UrlError};

#[cfg_attr(any(target_os = "macos", windows), allow(dead_code))]
pub(super) fn register_scheme() -> Result<(), UrlError> {
    Err(UrlError::Unavailable)
}

#[cfg_attr(any(target_os = "macos", windows), allow(dead_code))]
pub(super) fn claim_instance(
    _link: Option<&str>,
    _data_dir: &Path,
    _deliver: impl Fn(Received) + Send + 'static,
) -> Result<Instance, UrlError> {
    Ok(Instance::Primary)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F129 : « indisponible » sans paniquer, et le client démarre.
    #[test]
    fn links_are_unavailable_but_the_client_starts() {
        assert!(matches!(register_scheme(), Err(UrlError::Unavailable)));
        let instance = claim_instance(Some("disvoice://h:1?fp=00"), Path::new("."), |_| {});
        assert_eq!(instance.unwrap(), Instance::Primary);
    }
}
