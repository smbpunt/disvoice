//! Partageurs vers spectateurs (F120, F125) : logique pure, sans réseau.
//! Qui reçoit quelle trame d'un partage, quand demander une image clé, et
//! ce que le plafond de débit laisse passer.
//!
//! - Un spectateur ne reçoit rien tant que sa session n'est pas prête
//!   (connectée, avec sa piste de réception) ; il commence par une image
//!   clé, et le son du partage ne lui est relayé qu'ensuite.
//! - Une image clé est demandée quand un spectateur devient prêt (session
//!   établie, rouverte, ou piste de réception ajoutée par renégociation),
//!   sur son PLI, et à chaque bascule d'un partage à l'autre. Tant qu'un
//!   spectateur prêt l'attend, chaque image du partage la redemande, au
//!   rythme du limiteur.
//! - Un trou dans le flux (image refusée par le plafond, ou trou dans ce
//!   que le partageur a envoyé) remet tous les spectateurs du partage en
//!   attente d'une image clé, et la demande : aucun ne reçoit une image
//!   qu'il ne pourrait pas décoder. De même quand la session du partageur
//!   est rouverte.
//! - Le plafond compte ce qui est relayé : une image que personne ne peut
//!   recevoir ne l'use pas, pour qu'une image clé attendue y trouve place.

use std::collections::HashMap;
use std::time::Instant;

use disvoice_protocol::{ErrorCode, ShareAudio, UserId, VideoBitrate};

use super::budget::ShareBudget;
use super::keyframe::KeyframeLimiter;

/// Ce que le relais regarde d'une image reçue du partageur.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FrameInfo {
    /// Taille, en octets.
    pub(crate) bytes: usize,
    /// Image clé.
    pub(crate) keyframe: bool,
    /// Rien ne manque depuis l'image précédente du partageur.
    pub(crate) contiguous: bool,
}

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

    /// La session de `viewer` vient de devenir prête à recevoir l'image
    /// (établie, rouverte, ou piste ajoutée) : il repart d'une image clé,
    /// demandée au partage regardé.
    pub(crate) fn viewer_ready(&mut self, viewer: UserId) {
        let Some(watch) = self.viewers.get_mut(&viewer) else {
            return;
        };
        watch.needs_keyframe = true;
        if let Some(share) = self.shares.get_mut(&watch.sharer) {
            share.keyframes.ask();
        }
    }

    /// La session de `sharer` vient d'être établie (ou rouverte après une
    /// perte d'ICE) : son flux repart de zéro, ses spectateurs attendent
    /// une image clé.
    pub(crate) fn sharer_ready(&mut self, sharer: UserId) {
        if let Some(share) = self.shares.get_mut(&sharer) {
            lose_frame(share, &mut self.viewers);
        }
    }

    /// `viewer` signale une image perdue (PLI ou FIR) : une image clé est
    /// demandée au partage regardé.
    pub(crate) fn viewer_wants_keyframe(&mut self, viewer: UserId) {
        let Some(watch) = self.viewers.get(&viewer) else {
            return;
        };
        if let Some(share) = self.shares.get_mut(&watch.sharer) {
            share.keyframes.ask();
        }
    }

    /// Spectateurs à qui relayer une image de `sharer` reçue à `now`,
    /// parmi ceux dont la session est prête (`ready`). Ceux qui attendent
    /// une image clé ne reçoivent qu'elle ; s'il en reste qui l'attendent,
    /// elle est redemandée. Une image refusée par le plafond, ou un trou
    /// dans le flux du partageur, remet tout le partage en attente.
    pub(crate) fn video_targets(
        &mut self,
        sharer: UserId,
        frame: FrameInfo,
        now: Instant,
        ready: impl Fn(UserId) -> bool,
        targets: &mut Vec<UserId>,
    ) {
        let Some(share) = self.shares.get_mut(&sharer) else {
            return;
        };
        if !frame.contiguous && !frame.keyframe {
            lose_frame(share, &mut self.viewers);
            return;
        }
        let first = targets.len();
        let mut still_waiting = false;
        for viewer in &share.viewers {
            let (Some(watch), true) = (self.viewers.get(viewer), ready(*viewer)) else {
                continue;
            };
            if watch.needs_keyframe && !frame.keyframe {
                still_waiting = true;
            } else {
                targets.push(*viewer);
            }
        }
        if targets.len() > first && !share.budget.admit(frame.bytes, now) {
            targets.truncate(first);
            lose_frame(share, &mut self.viewers);
            return;
        }
        for viewer in &targets[first..] {
            if let Some(watch) = self.viewers.get_mut(viewer) {
                watch.needs_keyframe = false;
            }
        }
        if still_waiting {
            share.keyframes.ask();
        } else if frame.keyframe {
            share.keyframes.keyframe_arrived();
        }
    }

    /// Spectateurs à qui relayer une trame de son de `sharer`, de `bytes`
    /// octets reçue à `now` : seulement si le partage a été annoncé avec
    /// son son (F122), aux spectateurs prêts (`ready`) qui ont déjà reçu
    /// une image clé. Le son relayé compte dans le plafond sans jamais être
    /// refusé : il est borné à part (taille et cadence).
    pub(crate) fn audio_targets(
        &mut self,
        sharer: UserId,
        bytes: usize,
        now: Instant,
        ready: impl Fn(UserId) -> bool,
        targets: &mut Vec<UserId>,
    ) {
        let Some(share) = self.shares.get_mut(&sharer) else {
            return;
        };
        if share.audio != ShareAudio::WithAudio {
            return;
        }
        let first = targets.len();
        let viewers = &self.viewers;
        targets.extend(share.viewers.iter().copied().filter(|viewer| {
            ready(*viewer)
                && viewers
                    .get(viewer)
                    .is_some_and(|watch| !watch.needs_keyframe)
        }));
        if targets.len() > first {
            share.budget.charge(bytes, now);
        }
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

    /// La session de `sharer` ne peut pas recevoir la demande (absente,
    /// fermée ou pas établie) : elle est abandonnée. Ses spectateurs
    /// attendent toujours ; sa prochaine image non clé la refera.
    pub(crate) fn keyframe_undeliverable(&mut self, sharer: UserId) {
        if let Some(share) = self.shares.get_mut(&sharer) {
            share.keyframes.cancel();
        }
    }

    /// Prochaine demande d'image clé en attente de la fin de son
    /// intervalle, après `now`.
    pub(crate) fn next_deadline(&self, now: Instant) -> Option<Instant> {
        self.shares
            .values()
            .filter_map(|share| share.keyframes.deadline(now))
            .min()
    }
}

/// Trou dans le flux de `share` : tous ses spectateurs attendent une image
/// clé, demandée au partageur s'il en a.
fn lose_frame(share: &mut Share, viewers: &mut HashMap<UserId, Viewer>) {
    for viewer in &share.viewers {
        if let Some(watch) = viewers.get_mut(viewer) {
            watch.needs_keyframe = true;
        }
    }
    if !share.viewers.is_empty() {
        share.keyframes.ask();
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
mod tests;
