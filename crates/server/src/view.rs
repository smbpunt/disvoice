//! Ce que chaque session voit du serveur, et son suivi à chaud (F74, F75) :
//! état complet pour `welcome` et `view_refreshed`, sortie du vocal d'un
//! canal devenu invisible, arrêt des partages qui ne sont plus permis
//! (F119), changement de rôle. Les décisions viennent de `rights` ; ce
//! module assemble et prévient.

use disvoice_protocol::{
    ChannelId, ErrorCode, OnlineUser, Role, ServerMessage, ServerSnapshot, ShareInfo,
    ShareStopReason, UserId, VoiceLeaveReason, VoiceState,
};

use crate::hub::{LayoutRevision, OnlineSession};
use crate::layout::Applied;
use crate::net::{Context, internal};
use crate::rights::{self, Action, Viewer};
use crate::server_info::{self, Layout, LayoutStore, ServerView, SettingsStore, share_policy};
use crate::storage::StoreError;
use crate::voice::requests::read_layout;
use crate::voice::{Eviction, ShareOrder};

/// État du serveur vu par `user`, pour `welcome` et `view_refreshed`.
pub(crate) async fn snapshot_for(
    context: &Context,
    user: UserId,
    viewer: Viewer,
    users: Vec<OnlineUser>,
) -> Result<ServerSnapshot, ErrorCode> {
    let (settings, layout) = context
        .database
        .call(|store| Ok::<_, StoreError>((store.server_settings()?, store.layout()?)))
        .await
        .map_err(internal)?
        .map_err(internal)?;
    let voice = context.voice.snapshot().await.map_err(internal)?;
    let unread = crate::chat::unread_for(context, user, viewer.history_floor).await?;
    let view = ServerView {
        settings,
        layout,
        users,
        voice_states: voice.states,
        shares: voice.shares,
        unread,
    };
    Ok(server_info::snapshot(viewer, view))
}

/// Envoie `view_refreshed` à `user` s'il est en ligne : ce qu'il a le droit
/// de voir a changé.
pub(crate) async fn refresh(context: &Context, user: UserId) -> Result<(), ErrorCode> {
    let sessions = context.hub.sessions().await.map_err(internal)?;
    let Some(session) = sessions.iter().find(|session| session.user.user_id == user) else {
        return Ok(());
    };
    let viewer = session.viewer();
    let users = sessions
        .iter()
        .map(|session| session.user.clone())
        .collect();
    let server = snapshot_for(context, user, viewer, users).await?;
    let message = ServerMessage::ViewRefreshed { server };
    context.hub.send_to(user, message).await.map_err(internal)
}

/// Fait sortir du vocal ceux dont le canal a disparu ou leur est devenu
/// invisible. Appelé une fois le registre à jour (nouvelle disposition ou
/// nouveau rôle) : `voice_left` ne part qu'à ceux qui voient encore le
/// canal ; les autres l'ont déjà perdu avec ses présences.
async fn evict_unseen(context: &Context, layout: &Layout) -> Result<(), ErrorCode> {
    let sessions = context.hub.sessions().await.map_err(internal)?;
    let states = context.voice.states().await.map_err(internal)?;
    let seats = unseen_seats(states, layout, &sessions);
    if seats.is_empty() {
        return Ok(());
    }
    context.voice.evict(seats).await
}

/// Nouveau rôle de `user` (promotion, rétrogradation, jeton admin) : le
/// registre filtre aussitôt avec le nouveau rôle (`role_changed` diffusé),
/// un admin rétrogradé quitte un vocal réservé, puis la cible reçoit
/// `view_refreshed` (F75).
pub(crate) async fn change_role(
    context: &Context,
    user: UserId,
    role: Role,
) -> Result<(), ErrorCode> {
    context.hub.set_role(user, role).await.map_err(internal)?;
    let layout = context
        .database
        .call(|store| store.layout())
        .await
        .map_err(internal)?
        .map_err(internal)?;
    evict_unseen(context, &layout).await?;
    stop_shares_against(context, &layout).await?;
    refresh(context, user).await
}

/// Arrête les partages que le droit de leur canal ne permet plus à leur
/// partageur (F119), après un changement de droit, de rôle ou un partage
/// annoncé pendant ce changement.
pub(crate) async fn stop_unallowed_shares(context: &Context) -> Result<(), ErrorCode> {
    let layout = read_layout(context).await?;
    stop_shares_against(context, &layout).await
}

async fn stop_shares_against(context: &Context, layout: &Layout) -> Result<(), ErrorCode> {
    let sessions = context.hub.sessions().await.map_err(internal)?;
    let shares = context.voice.snapshot().await.map_err(internal)?.shares;
    let unallowed = unallowed_shares(&shares, layout, &sessions);
    if unallowed.is_empty() {
        return Ok(());
    }
    let order = ShareOrder::Stop(unallowed, ShareStopReason::NotAllowed);
    context.voice.share(order).await
}

/// Partageurs que le droit de partager de leur canal n'autorise plus. Un
/// partageur inconnu du registre est traité comme un membre ; un canal
/// disparu est laissé à la sortie du vocal (`left_voice`).
fn unallowed_shares(
    shares: &[ShareInfo],
    layout: &Layout,
    sessions: &[OnlineSession],
) -> Vec<UserId> {
    shares
        .iter()
        .filter(|share| {
            let Some(channel) = layout.channels.iter().find(|c| c.id == share.channel_id) else {
                return false;
            };
            let role = sessions
                .iter()
                .find(|session| session.user.user_id == share.user_id)
                .map_or(Role::Member, |session| session.user.role);
            !rights::is_allowed(role, Action::Share(share_policy(channel.kind)))
        })
        .map(|share| share.user_id)
        .collect()
}

/// Nouvelle disposition, numérotée dans l'ordre des écritures : le registre
/// la prend aussitôt (`layout_changed` filtré pour chacun, diffusions
/// suivantes filtrées par la nouvelle politique), puis les places des
/// canaux devenus invisibles sont libérées et les sessions qui gagnent
/// l'accès à un canal existant reçoivent `view_refreshed` (canal rendu à
/// tous).
pub(crate) async fn publish_layout(
    context: &Context,
    applied: Applied,
    revision: LayoutRevision,
) -> Result<(), ErrorCode> {
    let Applied { before, after } = applied;
    let sessions = context.hub.sessions().await.map_err(internal)?;
    let gaining: Vec<UserId> = sessions
        .iter()
        .filter(|session| gains_access(session.user.role, &before, &after))
        .map(|session| session.user.user_id)
        .collect();
    context
        .hub
        .publish_layout(after.clone(), revision)
        .await
        .map_err(internal)?;
    evict_unseen(context, &after).await?;
    stop_shares_against(context, &after).await?;
    for user in gaining {
        refresh(context, user).await?;
    }
    Ok(())
}

/// Places du vocal à libérer : leur canal n'existe plus (`deleted`) ou
/// n'est plus visible par leur occupant, invitation comprise (F110,
/// `restricted`). Un occupant inconnu du registre (session en cours de
/// fermeture) est traité comme un membre sans invitation.
fn unseen_seats(
    states: Vec<VoiceState>,
    layout: &Layout,
    sessions: &[OnlineSession],
) -> Vec<Eviction> {
    states
        .into_iter()
        .filter_map(|state| {
            let viewer = sessions
                .iter()
                .find(|session| session.user.user_id == state.user_id)
                .map_or(Viewer::new(Role::Member, Default::default()), |session| {
                    session.viewer()
                });
            if rights::visible_channels(viewer, layout).contains(&state.channel_id) {
                return None;
            }
            Some(Eviction {
                user: state.user_id,
                channel: state.channel_id,
                reason: lost_seat_reason(layout, state.channel_id),
            })
        })
        .collect()
}

/// Raison du départ d'une place devenue inaccessible (F136) : canal
/// disparu (`deleted`) ou caché à son occupant (`restricted`).
pub(crate) fn lost_seat_reason(layout: &Layout, channel: ChannelId) -> VoiceLeaveReason {
    if layout.channels.iter().any(|known| known.id == channel) {
        VoiceLeaveReason::Restricted
    } else {
        VoiceLeaveReason::Deleted
    }
}

/// `role` voit-il désormais un canal qui existait déjà mais lui était caché ?
fn gains_access(role: Role, before: &Layout, after: &Layout) -> bool {
    let viewer = Viewer::new(role, Default::default());
    let seen_before = rights::visible_channels(viewer, before);
    rights::visible_channels(viewer, after)
        .iter()
        .any(|channel| {
            !seen_before.contains(channel) && before.channels.iter().any(|old| old.id == *channel)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rights::HistoryFloor;
    use disvoice_protocol::{
        ChannelAudience, ChannelId, ChannelInfo, ChannelKind, ChannelName, HistoryMode, Nickname,
        Position, SharePolicy,
    };

    fn channel(id: u64, audience: ChannelAudience) -> ChannelInfo {
        ChannelInfo {
            id: ChannelId::new(id).unwrap(),
            category_id: None,
            name: ChannelName::new(format!("c{id}")).unwrap(),
            kind: ChannelKind::Text,
            position: Position(0),
            history: HistoryMode::SinceJoin,
            audience,
            formatting: disvoice_protocol::ChannelFormatting::Enabled,
        }
    }

    fn layout(channels: Vec<ChannelInfo>) -> Layout {
        Layout {
            categories: Vec::new(),
            channels,
        }
    }

    fn session(id: u64, role: Role) -> OnlineSession {
        let user = OnlineUser {
            user_id: UserId::new(id).unwrap(),
            nickname: Nickname::new(format!("u{id}")).unwrap(),
            role,
        };
        OnlineSession::new(user, HistoryFloor::default())
    }

    fn seat(user: u64, channel: u64) -> VoiceState {
        VoiceState {
            user_id: UserId::new(user).unwrap(),
            channel_id: ChannelId::new(channel).unwrap(),
            server_mute: disvoice_protocol::ServerMute::Unmuted,
            self_voice: disvoice_protocol::SelfVoice::Open,
        }
    }

    fn eviction(user: u64, channel: u64, reason: VoiceLeaveReason) -> Eviction {
        Eviction {
            user: UserId::new(user).unwrap(),
            channel: ChannelId::new(channel).unwrap(),
            reason,
        }
    }

    #[test]
    fn hidden_or_deleted_channels_free_their_seats() {
        let after = layout(vec![
            channel(1, ChannelAudience::Everyone),
            channel(2, ChannelAudience::Admins),
        ]);
        let guest = OnlineSession {
            guest: ChannelId::new(2).ok(),
            ..session(3, Role::Member)
        };
        let sessions = [session(1, Role::Member), session(2, Role::Admin), guest];
        let states = vec![
            seat(1, 1),
            seat(1, 2),
            seat(2, 2),
            seat(2, 3),
            seat(9, 2),
            seat(3, 2),
        ];
        let freed = unseen_seats(states, &after, &sessions);
        // F136 : canal réservé → `restricted`, canal disparu → `deleted`.
        assert_eq!(
            freed,
            [
                eviction(1, 2, VoiceLeaveReason::Restricted),
                eviction(2, 3, VoiceLeaveReason::Deleted),
                eviction(9, 2, VoiceLeaveReason::Restricted),
            ]
        );
    }

    /// F119 : un changement de droit arrête les partages qui ne sont plus
    /// permis à leur partageur.
    #[test]
    fn shares_no_longer_allowed_are_listed() {
        let voice = |id, share| ChannelInfo {
            kind: ChannelKind::Voice {
                bitrate: disvoice_protocol::Bitrate::DEFAULT,
                share,
            },
            ..channel(id, ChannelAudience::Everyone)
        };
        let after = layout(vec![
            voice(1, SharePolicy::Admins),
            voice(2, SharePolicy::Nobody),
            voice(3, SharePolicy::Everyone),
        ]);
        let share = |user, channel| ShareInfo {
            user_id: UserId::new(user).unwrap(),
            channel_id: ChannelId::new(channel).unwrap(),
            source: disvoice_protocol::ShareSource::Screen,
            audio: disvoice_protocol::ShareAudio::Silent,
        };
        let sessions = [session(1, Role::Member), session(2, Role::Admin)];
        let shares = [
            share(1, 1),
            share(2, 1),
            share(2, 2),
            share(1, 3),
            share(1, 9),
        ];
        let stopped: Vec<u64> = unallowed_shares(&shares, &after, &sessions)
            .into_iter()
            .map(UserId::get)
            .collect();
        assert_eq!(stopped, [1, 2]);
    }

    #[test]
    fn only_a_channel_made_public_is_a_gain() {
        let reserved = layout(vec![channel(1, ChannelAudience::Admins)]);
        let public = layout(vec![channel(1, ChannelAudience::Everyone)]);
        assert!(gains_access(Role::Member, &reserved, &public));
        assert!(!gains_access(Role::Admin, &reserved, &public));
        assert!(!gains_access(Role::Member, &public, &reserved));
        // Un canal créé arrive par `layout_changed`, sans état complet.
        let created = layout(vec![
            channel(1, ChannelAudience::Admins),
            channel(2, ChannelAudience::Everyone),
        ]);
        assert!(!gains_access(Role::Member, &reserved, &created));
    }
}
