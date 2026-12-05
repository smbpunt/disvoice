//! Règles des mots de passe gardés et fichier `passwords.json`.

use super::*;

fn address(text: &str) -> ServerAddress {
    text.parse().unwrap()
}

fn password(text: &str) -> ServerPassword {
    ServerPassword::new(text).unwrap()
}

fn kept(saved: &SavedPasswords, server: &str) -> Option<String> {
    saved
        .get(&address(server))
        .map(|password| password.as_str().to_owned())
}

/// F130, F131, F133 : accepté → gardé ; changé par ce client →
/// remplacé ; refusé → effacé.
#[test]
fn accepted_password_is_kept_and_refused_one_forgotten() {
    let mut saved = SavedPasswords::empty(Path::new("."));
    let server = address("a.org");
    let first = password("sésame");
    let welcomed = PasswordEvent::Welcomed {
        access: ServerAccess::PasswordProtected,
        sent: Some(&first),
    };
    assert!(saved.apply(&server, welcomed));
    assert!(!saved.apply(&server, welcomed), "déjà gardé");
    assert_eq!(kept(&saved, "a.org").as_deref(), Some("sésame"));
    let second = password("ouvre-toi");
    assert!(saved.apply(&server, PasswordEvent::Changed(Some(&second))));
    assert_eq!(kept(&saved, "a.org").as_deref(), Some("ouvre-toi"));
    // Protégé par un autre admin : rien ne change avant le refus.
    let protected = PasswordEvent::AccessChanged(ServerAccess::PasswordProtected);
    assert!(!saved.apply(&server, protected));
    assert!(saved.apply(&server, PasswordEvent::Refused));
    assert_eq!(kept(&saved, "a.org"), None);
    assert!(!saved.apply(&server, PasswordEvent::Refused));
}

/// F132, F133 : retiré, devenu public (instantané, diffusion ou retrait
/// par ce client) → effacé ; les autres serveurs restent.
#[test]
fn removed_or_public_server_forgets_its_password() {
    let secret = password("sésame");
    let forgetting = [
        PasswordEvent::Removed,
        PasswordEvent::Changed(None),
        PasswordEvent::AccessChanged(ServerAccess::Public),
        PasswordEvent::Welcomed {
            access: ServerAccess::Public,
            sent: Some(&secret),
        },
    ];
    for event in forgetting {
        let mut saved = SavedPasswords::empty(Path::new("."));
        saved.apply(&address("a.org"), PasswordEvent::Changed(Some(&secret)));
        saved.apply(&address("b.org"), PasswordEvent::Changed(Some(&secret)));
        assert!(saved.apply(&address("a.org"), event));
        assert_eq!(kept(&saved, "a.org"), None);
        assert_eq!(kept(&saved, "b.org").as_deref(), Some("sésame"));
    }
    let mut saved = SavedPasswords::empty(Path::new("."));
    let anonymous = PasswordEvent::Welcomed {
        access: ServerAccess::PasswordProtected,
        sent: None,
    };
    assert!(!saved.apply(&address("a.org"), anonymous));
}

/// F131 à F133 : ce que les prochaines connexions envoient.
#[test]
fn sent_password_follows_refusals_access_and_own_changes() {
    let secret = password("sésame");
    let cleared = [
        PasswordEvent::Refused,
        PasswordEvent::AccessChanged(ServerAccess::Public),
        PasswordEvent::Welcomed {
            access: ServerAccess::Public,
            sent: Some(&secret),
        },
        PasswordEvent::Changed(None),
    ];
    for event in cleared {
        assert!(next_sent(event) == Some(None));
    }
    assert!(next_sent(PasswordEvent::Changed(Some(&secret))) == Some(Some(secret.clone())));
    let unchanged = [
        PasswordEvent::AccessChanged(ServerAccess::PasswordProtected),
        PasswordEvent::Welcomed {
            access: ServerAccess::PasswordProtected,
            sent: Some(&secret),
        },
        PasswordEvent::Removed,
    ];
    for event in unchanged {
        assert!(next_sent(event).is_none());
    }
}

#[test]
fn json_round_trip_and_validation() {
    let dir = Path::new(".");
    let mut saved = SavedPasswords::empty(dir);
    let secret = password("sésame");
    saved.apply(
        &address("[::1]:8000"),
        PasswordEvent::Changed(Some(&secret)),
    );
    let text = saved.to_json().unwrap();
    let read = SavedPasswords::from_json(dir, &text).unwrap();
    assert_eq!(kept(&read, "[::1]:8000").as_deref(), Some("sésame"));
    let bad_password = r#"{"version":1,"servers":[{"address":"h","password":""}]}"#;
    assert!(SavedPasswords::from_json(dir, bad_password).is_err());
    let bad_address = r#"{"version":1,"servers":[{"address":"h:abc","password":"x"}]}"#;
    assert!(SavedPasswords::from_json(dir, bad_address).is_err());
    let bad_version = r#"{"version":9,"servers":[]}"#;
    assert!(SavedPasswords::from_json(dir, bad_version).is_err());
}

/// Ni `Debug` ni une erreur de lecture ne montrent le mot de passe.
#[test]
fn password_never_shown_by_debug_or_errors() {
    let mut saved = SavedPasswords::empty(Path::new("."));
    let secret = password("sésame-secret");
    saved.apply(&address("a.org"), PasswordEvent::Changed(Some(&secret)));
    assert!(!format!("{saved:?}").contains("sésame-secret"));
    let broken = r#"{"version":1,"servers":[{"address":"a.org","password":"sésame-secret"#;
    let error = SavedPasswords::from_json(Path::new("."), broken).unwrap_err();
    assert!(!error.to_string().contains("sésame-secret"), "{error}");
    let control = "{\"version\":1,\"servers\":[{\"address\":\"a.org\",\"password\":\"sé\\u0007same-secret\"}]}";
    let error = SavedPasswords::from_json(Path::new("."), control).unwrap_err();
    assert!(!error.to_string().contains("same-secret"), "{error}");
}

/// F130 : le fichier survit à la relance et n'est lisible que par son
/// propriétaire.
#[test]
fn file_survives_save_and_load_and_is_private() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        kept(&SavedPasswords::load(dir.path()).unwrap(), "a.org"),
        None
    );
    let mut saved = SavedPasswords::empty(dir.path());
    let secret = password("sésame");
    saved.apply(&address("a.org"), PasswordEvent::Changed(Some(&secret)));
    saved.save().unwrap();
    let read = SavedPasswords::load(dir.path()).unwrap();
    assert_eq!(kept(&read, "a.org").as_deref(), Some("sésame"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.path().join(PASSWORD_FILE))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
