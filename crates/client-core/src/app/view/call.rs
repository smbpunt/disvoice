//! Vue d'appel (F181) : le salon vocal où l'on est, ses participants en
//! grand (en petit sous un partage regardé, F185) et un seul état sous
//! chaque nom ; membres en ligne (F183) et « En vocal · {salon} ».

use disvoice_protocol::{ChannelId, SelfVoice};

use super::super::monogram::Monogram;
use super::{CallShareView, CallStatus, CallView, MemberView, MembersView, voice};
use crate::i18n::{Lang, VoiceLabel, VoiceText};
use crate::state::ServerState;

/// Ce que l'on sait d'un participant pour choisir son état (F181).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Presence {
    /// C'est moi.
    pub(super) me: bool,
    /// Il parle (F25).
    pub(super) speaking: bool,
    /// Micro et casque qu'il annonce (F140), inconnus avant l'annonce.
    pub(super) self_voice: Option<SelfVoice>,
    /// Micro coupé par un admin (F108).
    pub(super) server_muted: bool,
    /// Il partage son écran dans ce salon (F117).
    pub(super) sharing: bool,
}

/// Un seul état sous le nom, par priorité : coupé par un admin, casque
/// coupé, micro coupé, partage, parle, vous, sinon écoute. Une coupure
/// passe avant tout parce qu'elle dit pourquoi on ne l'entend pas ; le
/// partage passe avant la parole, que l'anneau montre déjà.
pub(super) fn status(presence: Presence) -> CallStatus {
    if presence.server_muted {
        return CallStatus::AdminMuted;
    }
    match presence.self_voice {
        Some(SelfVoice::Deafened) => return CallStatus::Deafened,
        Some(SelfVoice::Muted) => return CallStatus::Muted,
        Some(SelfVoice::Open) | None => {}
    }
    if presence.sharing {
        CallStatus::Sharing
    } else if presence.speaking {
        CallStatus::Speaking
    } else if presence.me {
        CallStatus::You
    } else {
        CallStatus::Listening
    }
}

/// Vue d'appel du salon vocal `channel` (F181), avec le partage qui y est
/// regardé (F185).
pub(super) fn view(
    state: &ServerState,
    channel: ChannelId,
    share: Option<CallShareView>,
    lang: Lang,
) -> CallView {
    let participants = voice::participants(state, channel, lang);
    CallView {
        channel,
        title: channel_name(state, channel)
            .unwrap_or_else(|| VoiceLabel::UnnamedChannel.text(lang).to_owned()),
        count: participants.len().to_string(),
        participants,
        share,
    }
}

/// Membres en ligne (F183), par pseudo sans tenir compte des capitales,
/// avec le salon vocal où ils sont. Le serveur n'envoie que les connectés :
/// aucun membre hors ligne n'est montré.
pub(super) fn members(state: &ServerState, lang: Lang) -> MembersView {
    let mut members: Vec<MemberView> = state
        .users()
        .iter()
        .map(|user| {
            let name = user.nickname.to_string();
            MemberView {
                user: user.user_id,
                monogram: Monogram::of(&name),
                activity: state
                    .voice_channel_of(user.user_id)
                    .and_then(|channel| in_voice(state, channel, lang)),
                name,
            }
        })
        .collect();
    members.sort_by_cached_key(|member| (member.name.to_lowercase(), member.user));
    MembersView {
        title: VoiceText::OnlineTitle(members.len()).text(lang),
        members,
    }
}

/// « En vocal · {salon} », si le salon est connu.
pub(super) fn in_voice(state: &ServerState, channel: ChannelId, lang: Lang) -> Option<String> {
    channel_name(state, channel).map(|name| VoiceText::InVoice(name).text(lang))
}

fn channel_name(state: &ServerState, channel: ChannelId) -> Option<String> {
    state
        .channels()
        .iter()
        .find(|known| known.id == channel)
        .map(|known| known.name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un état ajouté à une présence, et l'état affiché attendu.
    type Step = (fn(&mut Presence), CallStatus);

    /// Du plus faible au plus fort.
    const STEPS: [Step; 6] = [
        (|p| p.me = true, CallStatus::You),
        (|p| p.speaking = true, CallStatus::Speaking),
        (|p| p.sharing = true, CallStatus::Sharing),
        (|p| p.self_voice = Some(SelfVoice::Muted), CallStatus::Muted),
        (
            |p| p.self_voice = Some(SelfVoice::Deafened),
            CallStatus::Deafened,
        ),
        (|p| p.server_muted = true, CallStatus::AdminMuted),
    ];

    /// F181 : chaque état seul donne son texte ; « Écoute » sans rien, ou
    /// micro et casque ouverts.
    #[test]
    fn each_presence_alone_gives_its_status() {
        assert_eq!(status(Presence::default()), CallStatus::Listening);
        let open = Presence {
            self_voice: Some(SelfVoice::Open),
            ..Presence::default()
        };
        assert_eq!(status(open), CallStatus::Listening);
        for (add, expected) in STEPS {
            let mut presence = Presence::default();
            add(&mut presence);
            assert_eq!(status(presence), expected, "{presence:?}");
        }
    }

    /// F181 : l'ordre de priorité, en ajoutant à chaque pas un état de
    /// rang supérieur à tous les précédents : c'est lui qui s'affiche.
    #[test]
    fn the_higher_status_wins() {
        let mut presence = Presence::default();
        for (add, expected) in STEPS {
            add(&mut presence);
            assert_eq!(status(presence), expected, "{presence:?}");
        }
    }

    /// F181 : chaque paire d'états voisins, seule : le plus fort s'affiche.
    /// « Partage son écran » l'emporte aussi sur « Vous » sans parole.
    #[test]
    fn each_neighbouring_pair_shows_the_stronger() {
        for pair in STEPS.windows(2) {
            let [(weaker, _), (stronger, expected)] = pair else {
                unreachable!("fenêtres de deux");
            };
            // Micro puis casque coupés : le casque coupé remplace le micro
            // coupé, comme dans le client.
            let mut presence = Presence::default();
            weaker(&mut presence);
            stronger(&mut presence);
            assert_eq!(status(presence), *expected, "{presence:?}");
        }
        let me_sharing = Presence {
            me: true,
            sharing: true,
            ..Presence::default()
        };
        assert_eq!(status(me_sharing), CallStatus::Sharing);
    }

    /// F181 : « Parle » en accent, comme l'anneau ; « Coupé par un admin »
    /// en rouge, comme son pictogramme ; le reste atténué.
    #[test]
    fn each_status_has_its_tone() {
        use super::super::StatusTone;
        let tones = STEPS.map(|(_, status)| status.tone());
        assert_eq!(
            tones,
            [
                StatusTone::Muted,
                StatusTone::Accent,
                StatusTone::Muted,
                StatusTone::Muted,
                StatusTone::Muted,
                StatusTone::Danger,
            ]
        );
        assert_eq!(CallStatus::Listening.tone(), StatusTone::Muted);
    }

    /// Un admin coupe le micro de quelqu'un qui parle, partage et a coupé
    /// son casque : « Coupé par un admin » seul.
    #[test]
    fn admin_mute_hides_everything_else() {
        let presence = Presence {
            me: true,
            speaking: true,
            self_voice: Some(SelfVoice::Deafened),
            server_muted: true,
            sharing: true,
        };
        assert_eq!(status(presence), CallStatus::AdminMuted);
    }
}
