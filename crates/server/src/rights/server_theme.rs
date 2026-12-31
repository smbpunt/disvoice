//! Rights on the theme of the server (F506, F507): an admin imports,
//! replaces or removes it, a member never. Every connected session reads it,
//! its background image included: only the token is asked for it.

use super::{Action, Denied, Powers, authorize};

/// Authorizes a change of the theme of the server, from the upload of its
/// image to its removal: admins only, like the name of the server.
pub(crate) fn authorize_server_theme(powers: Powers) -> Result<(), Denied> {
    authorize(powers, Action::ManageServer)
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::ErrorCode;

    use super::*;

    #[test]
    fn only_an_admin_changes_the_theme_of_the_server() {
        assert_eq!(authorize_server_theme(Powers::admin()), Ok(()));
        assert_eq!(
            authorize_server_theme(Powers::member()).map_err(ErrorCode::from),
            Err(ErrorCode::Forbidden)
        );
    }
}
