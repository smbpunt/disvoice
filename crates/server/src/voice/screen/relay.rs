//! Partageurs vers spectateurs (F120, F125) : logique pure, sans réseau.
//! Qui reçoit quelle trame d'un partage, quand demander une image clé, et
//! ce que le plafond de débit laisse passer.
//!
//! - Un spectateur ne reçoit rien tant que sa session n'est pas prête
//!   (connectée, avec sa piste de réception) ; il commence par une image
//!   clé, et le son du partage ne lui est relayé qu'ensuite.
//! - Une image clé est demandée quand un spectateur devient prêt, sur son
//!   PLI, et à chaque bascule d'un partage à l'autre. Tant qu'un spectateur
//!   prêt l'attend (demande ou image clé perdue, image clé au-delà du
//!   plafond), chaque image du partage la redemande, au rythme du limiteur.

use std::collections::HashMap;
use std::time::Instant;

use disvoice_protocol::{ErrorCode, ShareAudio, UserId, VideoBitrate};

use super::budget::ShareBudget;
use super::keyframe::KeyframeLimiter;

/// Un partage relayé.
#[derive(Debug)]
struct Share {
    /// Spectateurs, dans l'ordre de leur arrivée.
    viewers: Vec<UserId>,
    /// Le partage a été annoncé avec son son (F122).
    audio: ShareAudio,
    keyframes: KeyframeLimiter,
    budget: ShareBudget,
}

/// Un spectateur et le partage qu'il regarde.
#[derive(Debug, Clone, Copy)]
struct Viewer {
    sharer: UserId,
    /// N'a pas encore reçu d'image clé de ce partage.
    needs_keyframe: bool,
}

/// Partages relayés et leurs spectateurs.
#[derive(Debug)]
pub(crate) struct Fanout {
    shares: HashMap<UserId, Share>,
    viewers: HashMap<UserId, Viewer>,
    cap: VideoBitrate,
}

impl Fanout {
    /// Aucun partage ; plafond de débit `cap`.
    pub(crate) fn new(cap: VideoBitrate) -> Self {
        Self {
            shares: HashMap::new(),
            viewers: HashMap::new(),
            cap,
        }
    }

    /// Nouveau plafond, appliqué à chaud à tous les partages.
    pub(crate) fn set_cap(&mut self, cap: VideoBitrate, now: Instant) {
        self.cap = cap;
        for share in self.shares.values_mut() {
            share.budget = ShareBudget::new(cap, now);
        }
    }

    /// `sharer` commence à partager, avec ou sans son.
    pub(crate) fn start(&mut self, sharer: UserId, audio: ShareAudio, now: Instant) {
        let share = Share {
            viewers: Vec::new(),
            audio,
            keyframes: KeyframeLimiter::default(),
            budget: ShareBudget::new(self.cap, now),
        };
        self.shares.insert(sharer, share);
    }

    /// Le partage de `sharer` s'arrête : ses spectateurs ne regardent plus
    /// rien.
    pub(crate) fn stop(&mut self, sharer: UserId) {
        if let Some(share) = self.shares.remove(&sharer) {
            for viewer in share.viewers {
                self.viewers.remove(&viewer);
            }
        }
    }

    /// `viewer` regarde le partage de `sharer`, à la place du précédent ;
    /// `ready` : sa session peut déjà recevoir, et l'image clé est demandée.
    pub(crate) fn watch(&mut self, viewer: UserId, sharer: UserId, ready: bool) {
        self.unwatch(viewer);
        let Some(share) = self.shares.get_mut(&sharer) else {
            return;
        };
        share.viewers.push(viewer);
        if ready {
            share.keyframes.ask();
        }
        let watch = Viewer {
            sharer,
            needs_keyframe: true,
        };
        self.viewers.insert(viewer, watch);
    }

    /// `viewer` ne regarde plus rien.
    pub(crate) fn unwatch(&mut self, viewer: UserId) {
        let Some(watch) = self.viewers.remove(&viewer) else {
            return;
        };
        if let Some(share) = self.shares.get_mut(&watch.sharer) {
            share.viewers.retain(|other| *other != viewer);
        }
    }

    /// `user` quitte le vocal : son partage s'arrête, il ne regarde plus.
    pub(crate) fn left(&mut self, user: UserId) {
        self.stop(user);
        self.unwatch(user);
    }

    /// `user` partage-t-il ou regarde-t-il quelque chose ?
    pub(crate) fn has_use(&self, user: UserId) -> bool {
        self.shares.contains_key(&user) || self.viewers.contains_key(&user)
    }

    /// La session de `viewer` vient de devenir prête, ou il signale une
    /// image perdue (PLI) : une image clé est demandée au partage regardé.
    pub(crate) fn viewer_wants_keyframe(&mut self, viewer: UserId) {
        let Some(watch) = self.viewers.get(&viewer) else {
            return;
        };
        if let Some(share) = self.shares.get_mut(&watch.sharer) {
            share.keyframes.ask();
        }
    }

    /// Une image de `bytes` octets de `sharer`, reçue à `now`, est-elle à
    /// relayer ? Non s'il ne partage pas ou s'il dépasse le plafond.
    pub(crate) fn admit_video(&mut self, sharer: UserId, bytes: usize, now: Instant) -> bool {
        self.shares
            .get_mut(&sharer)
            .is_some_and(|share| share.budget.admit(bytes, now))
    }

    /// Une trame de son de `sharer` est-elle à relayer ? Seulement si son
    /// partage a été annoncé avec le son, et sous le plafond.
    pub(crate) fn admit_audio(&mut self, sharer: UserId, bytes: usize, now: Instant) -> bool {
        self.shares.get_mut(&sharer).is_some_and(|share| {
            share.audio == ShareAudio::WithAudio && share.budget.admit(bytes, now)
        })
    }

    /// Spectateurs à qui relayer une image de `sharer` (`keyframe` : image
    /// clé), parmi ceux dont la session est prête (`ready`). Ceux qui
    /// attendent une image clé la reçoivent et n'attendent plus ; s'il en
    /// reste qui l'attendent, elle est redemandée.
    pub(crate) fn video_targets(
        &mut self,
        sharer: UserId,
        keyframe: bool,
        ready: impl Fn(UserId) -> bool,
        targets: &mut Vec<UserId>,
    ) {
        let Some(share) = self.shares.get_mut(&sharer) else {
            return;
        };
        let mut still_waiting = false;
        for viewer in &share.viewers {
            let (Some(watch), true) = (self.viewers.get_mut(viewer), ready(*viewer)) else {
                continue;
            };
            if watch.needs_keyframe && !keyframe {
                still_waiting = true;
                continue;
            }
            watch.needs_keyframe = false;
            targets.push(*viewer);
        }
        if still_waiting {
            share.keyframes.ask();
        } else if keyframe {
            share.keyframes.keyframe_arrived();
        }
    }

    /// Spectateurs à qui relayer le son de `sharer` : prêts (`ready`) et
    /// ayant déjà reçu une image clé.
    pub(crate) fn audio_targets(
        &self,
        sharer: UserId,
        ready: impl Fn(UserId) -> bool,
        targets: &mut Vec<UserId>,
    ) {
        let Some(share) = self.shares.get(&sharer) else {
            return;
        };
        targets.extend(share.viewers.iter().copied().filter(|viewer| {
            ready(*viewer)
                && self
                    .viewers
                    .get(viewer)
                    .is_some_and(|watch| !watch.needs_keyframe)
        }));
    }

    /// Partageurs à qui envoyer une demande d'image clé à `now`.
    pub(crate) fn due_keyframe_requests(&self, now: Instant, due: &mut Vec<UserId>) {
        due.extend(
            self.shares
                .iter()
                .filter(|(_, share)| share.keyframes.is_due(now))
                .map(|(sharer, _)| *sharer),
        );
    }

    /// La demande d'image clé de `sharer` est partie à `now`.
    pub(crate) fn keyframe_requested(&mut self, sharer: UserId, now: Instant) {
        if let Some(share) = self.shares.get_mut(&sharer) {
            share.keyframes.sent(now);
        }
    }

    /// Prochaine demande d'image clé en attente de la fin de son intervalle.
    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        self.shares
            .values()
            .filter_map(|share| share.keyframes.deadline())
            .min()
    }
}

/// La session WebSocket `serial` peut-elle ouvrir (ou renégocier) la
/// session `screen` ? Seulement si c'est elle qui occupe la place dans le
/// vocal (`seat`), et si l'utilisateur partage ou regarde (`in_use`).
pub(crate) fn may_open(seat: Option<u64>, serial: u64, in_use: bool) -> Result<(), ErrorCode> {
    if seat == Some(serial) && in_use {
        Ok(())
    } else {
        Err(ErrorCode::InvalidState)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    fn fanout(now: Instant) -> Fanout {
        let mut fanout = Fanout::new(VideoBitrate::DEFAULT);
        fanout.start(user(1), ShareAudio::WithAudio, now);
        fanout.start(user(2), ShareAudio::Silent, now);
        fanout
    }

    /// Seule la session assise dans le vocal, qui partage ou regarde, ouvre
    /// sa session `screen`.
    #[test]
    fn only_the_seated_session_in_use_may_open() {
        assert_eq!(may_open(Some(4), 4, true), Ok(()));
        let refused = Err(ErrorCode::InvalidState);
        assert_eq!(may_open(Some(4), 4, false), refused);
        assert_eq!(may_open(Some(4), 5, true), refused);
        assert_eq!(may_open(None, 4, true), refused);
    }

    /// F122 : le son d'un partage annoncé sans son n'est pas relayé.
    #[test]
    fn a_silent_share_relays_no_sound() {
        let now = Instant::now();
        let mut fanout = fanout(now);
        assert!(fanout.admit_audio(user(1), 320, now));
        assert!(!fanout.admit_audio(user(2), 320, now));
        assert!(fanout.admit_video(user(2), 320, now));
    }

    fn video(fanout: &mut Fanout, sharer: u64, keyframe: bool, ready: &[u64]) -> Vec<u64> {
        let mut targets = Vec::new();
        let ready = |viewer: UserId| ready.contains(&viewer.get());
        fanout.video_targets(user(sharer), keyframe, ready, &mut targets);
        targets.into_iter().map(UserId::get).collect()
    }

    fn audio(fanout: &Fanout, sharer: u64, ready: &[u64]) -> Vec<u64> {
        let mut targets = Vec::new();
        let ready = |viewer: UserId| ready.contains(&viewer.get());
        fanout.audio_targets(user(sharer), ready, &mut targets);
        targets.into_iter().map(UserId::get).collect()
    }

    fn due(fanout: &Fanout, now: Instant) -> Vec<u64> {
        let mut due = Vec::new();
        fanout.due_keyframe_requests(now, &mut due);
        due.into_iter().map(UserId::get).collect()
    }

    /// F120 : rien n'est relayé à qui ne regarde pas, ni avant que sa
    /// session soit prête ; il commence par une image clé, le son suit.
    #[test]
    fn spectators_start_with_a_keyframe_then_get_the_sound() {
        let now = Instant::now();
        let mut fanout = fanout(now);
        assert!(video(&mut fanout, 1, true, &[3, 4]).is_empty(), "personne");
        fanout.watch(user(3), user(1), false);
        assert!(video(&mut fanout, 1, true, &[]).is_empty(), "pas prêt");
        assert!(video(&mut fanout, 1, false, &[3]).is_empty(), "image clé");
        assert!(audio(&fanout, 1, &[3]).is_empty(), "son après l'image clé");
        assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
        assert_eq!(video(&mut fanout, 1, false, &[3]), [3]);
        assert_eq!(audio(&fanout, 1, &[3]), [3]);
        assert!(
            video(&mut fanout, 2, true, &[3]).is_empty(),
            "autre partage"
        );
    }

    /// F120 : une image clé est demandée quand le spectateur est prêt, au
    /// plus une fois par 500 ms, et pas de nouveau quand elle est arrivée.
    #[test]
    fn keyframes_are_requested_for_ready_spectators() {
        let now = Instant::now();
        let mut fanout = fanout(now);
        fanout.watch(user(3), user(1), false);
        assert!(due(&fanout, now).is_empty(), "session pas prête");
        fanout.viewer_wants_keyframe(user(3));
        assert_eq!(due(&fanout, now), [1]);
        fanout.keyframe_requested(user(1), now);
        // Deuxième spectateur déjà prêt : demande retenue 500 ms.
        fanout.watch(user(4), user(1), true);
        assert!(due(&fanout, now + Duration::from_millis(100)).is_empty());
        assert_eq!(
            fanout.next_deadline(),
            Some(now + Duration::from_millis(500))
        );
        // L'image clé de la première demande sert les deux.
        assert_eq!(video(&mut fanout, 1, true, &[3, 4]), [3, 4]);
        assert!(due(&fanout, now + Duration::from_secs(1)).is_empty());
        // Un spectateur prêt qui attend encore (image clé perdue) : chaque
        // image redemande, au rythme du limiteur.
        fanout.watch(user(5), user(1), false);
        assert_eq!(video(&mut fanout, 1, false, &[3, 4]), [3, 4]);
        assert!(due(&fanout, now + Duration::from_secs(1)).is_empty());
        assert_eq!(video(&mut fanout, 1, false, &[3, 4, 5]), [3, 4]);
        assert_eq!(due(&fanout, now + Duration::from_secs(1)), [1]);
        fanout.keyframe_requested(user(1), now + Duration::from_secs(1));
        assert_eq!(video(&mut fanout, 1, true, &[3, 4, 5]), [3, 4, 5]);
        assert!(due(&fanout, now + Duration::from_secs(2)).is_empty());
        // Un PLI redemande.
        fanout.viewer_wants_keyframe(user(4));
        assert_eq!(due(&fanout, now + Duration::from_secs(2)), [1]);
    }

    /// Bascule d'un partage à l'autre : on repart d'une image clé du
    /// nouveau, sans rien recevoir de l'ancien.
    #[test]
    fn switching_shares_restarts_from_a_keyframe() {
        let now = Instant::now();
        let mut fanout = fanout(now);
        fanout.watch(user(3), user(1), true);
        assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
        fanout.watch(user(3), user(2), true);
        assert_eq!(due(&fanout, now), [2]);
        assert!(video(&mut fanout, 1, false, &[3]).is_empty());
        assert!(video(&mut fanout, 2, false, &[3]).is_empty());
        assert_eq!(video(&mut fanout, 2, true, &[3]), [3]);
        fanout.unwatch(user(3));
        assert!(video(&mut fanout, 2, true, &[3]).is_empty());
        assert!(!fanout.has_use(user(3)));
    }

    /// F124 : un partage arrêté n'a plus de spectateurs ; quitter le vocal
    /// arrête son partage et ce qu'on regardait.
    #[test]
    fn stopped_shares_and_departures_release_everyone() {
        let now = Instant::now();
        let mut fanout = fanout(now);
        fanout.watch(user(3), user(1), true);
        fanout.watch(user(1), user(2), true);
        assert!(fanout.has_use(user(3)));
        fanout.left(user(1));
        assert!(!fanout.has_use(user(3)), "son partage s'est arrêté");
        assert!(!fanout.has_use(user(1)));
        assert!(!fanout.admit_video(user(1), 10, now), "plus de partage");
        assert!(video(&mut fanout, 2, true, &[1]).is_empty());
        fanout.stop(user(2));
        assert!(!fanout.has_use(user(2)));
    }

    /// F125 : le plafond s'applique à chaque partage, et change à chaud.
    #[test]
    fn the_cap_holds_each_share_and_changes_live() {
        let now = Instant::now();
        let mut fanout = Fanout::new(VideoBitrate::from_kbps(1000).unwrap());
        fanout.start(user(1), ShareAudio::Silent, now);
        // 125 000 octets par seconde, une seconde de rafale : la trame qui
        // la dépasse passe encore, la suivante non.
        assert!(fanout.admit_video(user(1), 125_000, now));
        assert!(fanout.admit_video(user(1), 125_000, now + Duration::from_millis(10)));
        assert!(!fanout.admit_video(user(1), 1_000, now + Duration::from_millis(20)));
        fanout.set_cap(VideoBitrate::from_kbps(8000).unwrap(), now);
        assert!(fanout.admit_video(user(1), 900_000, now + Duration::from_millis(10)));
        assert!(!fanout.admit_video(user(2), 1, now), "pas de partage");
    }
}
