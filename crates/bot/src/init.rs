//! `disvoice-bot init` (F91): dedicated identity in the bot folder,
//! distinct from the client's and the MCP's, certificate pinning on the
//! first connection, then the public key and the `admins` line to add
//! on the server side.

use std::path::Path;

use anyhow::Context;
use disvoice_client_core::admin_tools::version_refusal;
use disvoice_client_core::{
    ConnectError, ConnectRequest, Fingerprint, IDENTITY_FILE, Identity, IdentityOrigin,
    KnownServers, Role, connect,
};
use disvoice_protocol::PublicKey;

/// What the trial connection learned.
struct Pinned {
    fingerprint: Fingerprint,
    role: Role,
}

/// Creates (or reloads) the identity, connects once to pin the
/// certificate, and prints what must be declared on the server side.
pub fn init(dir: &Path, request: &ConnectRequest) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("création de {}", dir.display()))?;
    let (identity, origin) = Identity::load_or_create(dir)
        .with_context(|| format!("identité du bot dans {}", dir.display()))?;
    let mut known = KnownServers::load(dir).context("lecture des serveurs connus")?;
    let runtime = tokio::runtime::Runtime::new()?;
    let pinned = runtime.block_on(async {
        let connection = connect(request, &identity, &mut known)
            .await
            .map_err(|error| explain(error, request))?;
        let pinned = Pinned {
            fingerprint: connection.certificate_fingerprint(),
            role: connection.welcome().role(),
        };
        if let Err(error) = connection.close().await {
            tracing::debug!("closing the trial connection: {error}");
        }
        anyhow::Ok(pinned)
    })?;
    report(dir, origin, request, &pinned, identity.public_key());
    Ok(())
}

/// Identity and certificate pinned by `init`; clear refusal otherwise.
pub fn load(dir: &Path, request: &ConnectRequest) -> anyhow::Result<(Identity, KnownServers)> {
    if !dir.join(IDENTITY_FILE).exists() {
        anyhow::bail!(
            "aucune identité dans {} : lancer d'abord `disvoice-bot init`",
            dir.display()
        );
    }
    let (identity, _) = Identity::load_or_create(dir).context("lecture de l'identité")?;
    let known = KnownServers::load(dir).context("lecture des serveurs connus")?;
    if known.pinned(&request.address).is_none() {
        anyhow::bail!(
            "certificat de {} non épinglé : lancer d'abord `disvoice-bot init`",
            request.address
        );
    }
    Ok((identity, known))
}

fn explain(error: ConnectError, request: &ConnectRequest) -> anyhow::Error {
    if let Some(versions) = version_refusal(&error) {
        return anyhow::Error::new(error).context(versions);
    }
    let hint = match &error {
        ConnectError::CertificateChanged { .. } => format!(
            "le certificat de {} a changé depuis l'épinglage : possible usurpation. Si le \
             serveur a été réinstallé, vérifier l'empreinte auprès de son admin, puis retirer \
             son entrée de {} dans le dossier du bot.",
            request.address,
            disvoice_client_core::KNOWN_SERVERS_FILE
        ),
        ConnectError::Rejected(_) => "le serveur refuse la connexion : mot de passe dans \
             DISVOICE_SERVER_PASSWORD, pseudo libre (server.nickname) ?"
            .to_owned(),
        ConnectError::Io(_)
        | ConnectError::Tls(_)
        | ConnectError::UnsupportedVersion { .. }
        | ConnectError::InvalidHost(_)
        | ConnectError::MissingCertificate
        | ConnectError::Timeout
        | ConnectError::KnownServers(_)
        | ConnectError::Connection(_) => format!("serveur {} injoignable ?", request.address),
    };
    anyhow::Error::new(error).context(hint)
}

/// Result of `init`, for the human who runs it.
fn report(
    dir: &Path,
    origin: IdentityOrigin,
    request: &ConnectRequest,
    pinned: &Pinned,
    key: PublicKey,
) {
    let identity = match origin {
        IdentityOrigin::Created => "créée",
        IdentityOrigin::Loaded => "déjà présente",
    };
    println!("Identité du bot {identity} dans {}", dir.display());
    println!(
        "Certificat de {} épinglé : {}",
        request.address, pinned.fingerprint
    );
    println!("  (à comparer avec l'empreinte affichée au démarrage du serveur)");
    println!("Clé publique du bot : {key}");
    println!();
    match pinned.role {
        Role::Admin => println!("Cette identité est déjà admin du serveur : rien à ajouter."),
        Role::Member => {
            println!(
                "Pour autoriser le bot, ajouter sa clé à la liste admins du fichier de \
                 configuration du serveur, à côté des clés déjà présentes :"
            );
            println!("  admins = [\"{key}\"]");
            println!("ou le promouvoir admin depuis le client pendant qu'il est connecté.");
        }
    }
    println!("Son canal (server.channel_id) doit être réservé aux admins : view = [].");
}
