//! The agreement that the server asks for before it shows a channel to more
//! roles, keeps one for less time, or takes a role from who sees a channel by it
//! (F596, F609, F614). The command is first refused, with what it would do; run
//! again with the code it printed, it goes through if it still does exactly
//! that.

use anyhow::{Context, bail};
use disvoice_client_core::Connection;
use disvoice_client_core::admin_tools::count_text;
use disvoice_protocol::{
    ChannelId, CleanupCount, ClientMessage, ErrorCode, Impact, ImpactId, ImpactKind, Kept,
    Retention, RoleIds, ServerSnapshot,
};

use crate::online::{Refused, ask};

/// What one agrees to, on the command line.
#[derive(Debug, clap::Args)]
pub(crate) struct Agreement {
    /// Accepte ce que la commande a dit qu'elle ferait : le code qu'elle a
    /// affiché.
    #[arg(long, value_name = "CODE")]
    confirm: Option<String>,
}

/// Sends the request, with the agreement given; without one that holds, prints
/// what it would do and how to agree to it. Nothing is then changed.
pub(crate) async fn ask_agreeing(
    connection: &mut Connection,
    request: impl Fn(Option<ImpactId>) -> ClientMessage,
    agreement: &Agreement,
) -> anyhow::Result<()> {
    let confirmed = agreement.confirm.as_deref().map(ImpactId::from_hex);
    let confirmed = confirmed.transpose().context("invalid code")?;
    let Err(error) = ask(connection, request(confirmed)).await else {
        return Ok(());
    };
    let Some(Refused(ErrorCode::ConfirmationRequired { impact })) = error.downcast_ref() else {
        return Err(error);
    };
    if confirmed.is_some() {
        println!("Le serveur a changé depuis ce code.");
    }
    println!("{}", impact_text(impact, &connection.welcome().server));
    if impact.kind == ImpactKind::Unknown {
        bail!("confirmation required, consequences unknown to this version");
    }
    println!("Rien n'a été modifié. Pour accepter, relancer la commande avec :");
    println!("  --confirm {}", impact.id.to_hex());
    bail!("confirmation required");
}

/// What the change would do, one line for each channel.
fn impact_text(impact: &Impact, server: &ServerSnapshot) -> String {
    let mut lines = Vec::new();
    let more = |total: u32, listed: usize| {
        let more = usize::try_from(total).unwrap_or(usize::MAX);
        let more = more.saturating_sub(listed);
        (more > 0).then(|| format!("  … et {more} de plus"))
    };
    match &impact.kind {
        ImpactKind::Unknown => lines.push(
            "Conséquences inconnues de cette version : rien n'a été modifié, mettre à jour pour le faire.".to_owned(),
        ),
        ImpactKind::Channels {
            opened,
            shortened,
            leaving,
        } => {
            let channels = opened.channels.as_slice();
            if !channels.is_empty() {
                lines.push("Visibles par plus de rôles :".to_owned());
            }
            lines.extend(channels.iter().map(|change| {
                let (before, after) = (&change.before, &change.after);
                seen_text(change.channel_id, (before, after), server)
            }));
            lines.extend(more(opened.total, channels.len()));
            let channels = shortened.channels.as_slice();
            if !channels.is_empty() {
                lines.push("Gardés moins longtemps :".to_owned());
            }
            lines.extend(channels.iter().map(|change| {
                let channel = channel_text(change.channel_id, server);
                let (before, after) = (kept_text(change.before), kept_text(change.after));
                format!("  {channel} : {before} → {after}")
            }));
            lines.extend(more(shortened.total, channels.len()));
            if *leaving != CleanupCount::default() {
                lines.push(format!(
                    "Supprimé aussitôt, environ : {}",
                    count_text(*leaving)
                ));
            }
        }
        ImpactKind::RoleDeleted {
            holders, closed, ..
        } => {
            lines.push(format!("Membres qui perdent ce rôle : {}", holders.get()));
            lines.push("Plus visibles par certains :".to_owned());
            let channels = closed.channels.as_slice();
            lines.extend(channels.iter().map(|change| {
                let (before, after) = (&change.before, &change.after);
                seen_text(change.channel_id, (before, after), server)
            }));
            lines.extend(more(closed.total, channels.len()));
        }
    }
    lines.join("\n")
}

/// « #staff : admins seulement → Membre, Modo ».
fn seen_text(
    channel: ChannelId,
    (before, after): (&RoleIds, &RoleIds),
    server: &ServerSnapshot,
) -> String {
    let channel = channel_text(channel, server);
    let (before, after) = (roles_text(before, server), roles_text(after, server));
    format!("  {channel} : {before} → {after}")
}

fn channel_text(id: ChannelId, server: &ServerSnapshot) -> String {
    let mut channels = server.channels.iter();
    match channels.find(|channel| channel.id == id) {
        Some(channel) => format!("#{}", channel.name),
        None => format!("canal n° {id}"),
    }
}

fn roles_text(roles: &RoleIds, server: &ServerSnapshot) -> String {
    if roles.as_slice().is_empty() {
        return "admins seulement".to_owned();
    }
    let known = server.roles.list.as_slice();
    let named = roles.as_slice().iter().map(|id| {
        let role = known.iter().find(|role| role.id == *id);
        role.map_or_else(|| format!("rôle n° {id}"), |role| role.name.to_string())
    });
    named.collect::<Vec<_>>().join(", ")
}

fn kept_text(kept: Kept) -> String {
    let (files, messages) = (
        retention_text(kept.keep_files),
        retention_text(kept.keep_messages),
    );
    format!("fichiers {files}, messages {messages}")
}

fn retention_text(retention: Retention) -> &'static str {
    match retention {
        Retention::Forever => "toujours",
        Retention::Days7 => "7 jours",
        Retention::Days30 => "30 jours",
        Retention::Days90 => "90 jours",
        Retention::Days365 => "365 jours",
        Retention::Unknown => "durée inconnue",
    }
}
