//! Sous-commande `config` : lire, planifier et appliquer la configuration
//! du serveur (F87 à F89), réservée aux admins. Le TOML est analysé par le
//! serveur ; ici, il est seulement lu et écrit.

use std::path::{Path, PathBuf};

use anyhow::Context;
use clap::Subcommand;
use disvoice_client_core::ConfigOutcome;
use disvoice_protocol::{ConfigRevision, ConfigText, DeletionPolicy, MAX_CONFIG_BYTES};

use crate::ServerArgs;
use crate::online::with_connection;

#[derive(Debug, Subcommand)]
pub(crate) enum ConfigCommand {
    /// Affiche la configuration courante (ou l'écrit dans `--output`) ; la
    /// révision est affichée sur la sortie d'erreur.
    Get {
        /// Fichier où écrire le TOML.
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Dit ce qu'appliquer ce fichier changerait, sans rien modifier.
    Plan {
        /// Fichier TOML voulu.
        file: PathBuf,
        /// Révision affichée par `config get`.
        #[arg(long)]
        base_revision: String,
    },
    /// Applique ce fichier, en entier ou pas du tout.
    Apply {
        /// Fichier TOML voulu.
        file: PathBuf,
        /// Révision affichée par `config get`.
        #[arg(long)]
        base_revision: String,
        /// Accepte les suppressions (canaux et leur historique, catégories,
        /// admins, bannissements).
        #[arg(long)]
        allow_deletions: bool,
    },
}

/// Exécute la sous-commande sur le serveur.
pub(crate) fn run(dir: &Path, server: &ServerArgs, command: ConfigCommand) -> anyhow::Result<()> {
    match command {
        ConfigCommand::Get { output } => get(dir, server, output),
        ConfigCommand::Plan {
            file,
            base_revision,
        } => {
            let (toml, base) = read_request(&file, &base_revision)?;
            with_connection(dir, server, |mut connection| async move {
                let plan = connection.plan_config(toml, base).await?;
                print_changes("Plan", &plan);
                Ok(connection)
            })
        }
        ConfigCommand::Apply {
            file,
            base_revision,
            allow_deletions,
        } => {
            let (toml, base) = read_request(&file, &base_revision)?;
            let deletions = if allow_deletions {
                DeletionPolicy::Allow
            } else {
                DeletionPolicy::Refuse
            };
            with_connection(dir, server, |mut connection| async move {
                let applied = connection.apply_config(toml, base, deletions).await?;
                print_changes("Appliqué", &applied);
                Ok(connection)
            })
        }
    }
}

fn get(dir: &Path, server: &ServerArgs, output: Option<PathBuf>) -> anyhow::Result<()> {
    let mut received = None;
    with_connection(dir, server, |mut connection| {
        let received = &mut received;
        async move {
            *received = Some(connection.get_config().await?);
            Ok(connection)
        }
    })?;
    let config = received.context("configuration non reçue")?;
    match output {
        Some(path) => std::fs::write(&path, config.toml.as_str())
            .with_context(|| format!("écriture de {}", path.display()))?,
        None => print!("{}", config.toml),
    }
    eprintln!("révision : {}", config.revision);
    Ok(())
}

/// Fichier et révision saisis, validés avant toute connexion.
fn read_request(file: &Path, base_revision: &str) -> anyhow::Result<(ConfigText, ConfigRevision)> {
    let text =
        std::fs::read_to_string(file).with_context(|| format!("lecture de {}", file.display()))?;
    let toml = ConfigText::new(text).with_context(|| {
        format!("fichier vide, trop grand ({MAX_CONFIG_BYTES} octets au plus) ou illisible")
    })?;
    let base = ConfigRevision::from_hex(base_revision.trim()).context("révision invalide")?;
    Ok((toml, base))
}

fn print_changes(title: &str, outcome: &ConfigOutcome) {
    if outcome.changes.is_empty() {
        println!("{title} : aucun changement.");
    } else {
        println!("{title} :");
        for change in &outcome.changes {
            println!("  [{:?}] {}", change.action, change.summary);
        }
    }
    println!("révision : {}", outcome.revision);
}
