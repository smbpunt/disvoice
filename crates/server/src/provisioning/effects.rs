//! Annonce d'une configuration appliquée : chaque session apprend ce qui a
//! changé par les événements habituels, filtrés par le registre d'après
//! `rights` (disposition, nom, débits par défaut, rôles), les partages qui
//! ne sont plus permis s'arrêtent et les identités bannies connectées sont
//! déconnectées.

use disvoice_protocol::{DisconnectReason, ErrorCode, PublicKey, ServerMessage, UserId};

use super::apply::Effects;
use crate::auth::login::UserLookup;
use crate::config::BanEntry;
use crate::hub::{LayoutRevision, Scope};
use crate::net::{Context, internal};

/// Diffuse les effets d'une application. `revision` numérote la nouvelle
/// disposition, prise dans le thread de la base juste après l'écriture.
pub(crate) async fn publish(
    context: &Context,
    effects: Effects,
    revision: LayoutRevision,
) -> Result<(), ErrorCode> {
    let Effects {
        layout,
        server_name,
        max_users,
        default_bitrate,
        share_max_bitrate,
        roles,
        bans,
    } = effects;
    if let Some(name) = server_name {
        broadcast(context, ServerMessage::ServerRenamed { name }).await?;
    }
    if let Some(bitrate) = default_bitrate {
        broadcast(context, ServerMessage::DefaultBitrateChanged { bitrate }).await?;
    }
    if let Some(max_bitrate) = share_max_bitrate {
        // Le relais applique le plafond à chaud (F125).
        context.voice.set_share_bitrate(max_bitrate);
        broadcast(context, ServerMessage::ShareBitrateChanged { max_bitrate }).await?;
    }
    if let Some(max_users) = max_users {
        // Relu en base à chaque connexion : personne n'est déconnecté.
        tracing::info!("maximum d'utilisateurs porté à {}", max_users.value());
    }
    if let Some(applied) = layout {
        // Vide aussi le vocal des canaux supprimés ou devenus invisibles,
        // et arrête les partages que le droit de leur canal ne permet plus.
        crate::view::publish_layout(context, applied, revision).await?;
    }
    for (key, role) in roles {
        if let Some(user) = user_of(context, key).await? {
            crate::view::change_role(context, user, role).await?;
        }
    }
    disconnect_banned(context, bans).await
}

async fn broadcast(context: &Context, message: ServerMessage) -> Result<(), ErrorCode> {
    context
        .hub
        .broadcast(Scope::Everyone, message)
        .await
        .map_err(internal)
}

/// Les identités bannies et connectées reçoivent `disconnected` ; les
/// autres seront refusées à leur prochaine connexion.
async fn disconnect_banned(context: &Context, bans: Vec<BanEntry>) -> Result<(), ErrorCode> {
    let now = context.clock.now();
    for ban in bans {
        if !ban.expiry.is_active_at(now) {
            continue;
        }
        if let Some(user) = user_of(context, ban.public_key).await? {
            let reason = DisconnectReason::Banned { expiry: ban.expiry };
            context
                .hub
                .disconnect(user, reason)
                .await
                .map_err(internal)?;
        }
    }
    Ok(())
}

/// Utilisateur de cette clé, s'il s'est déjà connecté.
async fn user_of(context: &Context, key: PublicKey) -> Result<Option<UserId>, ErrorCode> {
    let record = context
        .database
        .call(move |store| store.user_by_key(&key))
        .await
        .map_err(internal)?
        .map_err(internal)?;
    Ok(record.map(|record| record.id))
}
