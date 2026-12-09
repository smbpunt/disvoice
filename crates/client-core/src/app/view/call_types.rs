//! Vue d'appel (F181) et membres en ligne (F183), tels que l'interface
//! les dessine.

use disvoice_protocol::{ChannelId, UserId};

use super::{ParticipantView, ViewerView};
use crate::app::monogram::Monogram;

/// Vue d'appel : le salon vocal où l'on est, ses participants en grand
/// (F181), ou en petit au-dessus du partage regardé (F185). Le chat du
/// salon s'ouvre par un bouton, qui transmet `Intent::SelectChannel(channel)`
/// (F184).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallView {
    /// Salon vocal.
    pub channel: ChannelId,
    /// Nom du salon.
    pub title: String,
    /// Nombre de participants.
    pub count: String,
    /// Participants, avec l'anneau de qui parle, les pictogrammes du micro
    /// et du casque et l'état sous le nom ; un clic ouvre la fiche.
    pub participants: Vec<ParticipantView>,
    /// Partage regardé dans la vue d'appel (F185) : il prend la place des
    /// avatars, qui passent en petit au-dessus. Absent : avatars en grand.
    pub share: Option<CallShareView>,
}

/// Partage regardé dans la vue d'appel (F185), avec ce qu'il faut pour le
/// dessiner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallShareView {
    /// Ce qui prend la place des avatars.
    pub stage: ShareStage,
    /// Titre, état, volume et commandes du partage (F122, F123, F154).
    pub viewer: ViewerView,
}

/// Ce qui prend la place des avatars quand un partage est regardé dans la
/// vue d'appel (F185).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareStage {
    /// L'image du partage.
    Video,
    /// L'image est en plein écran (F154) : un rappel à sa place.
    Fullscreen,
    /// Une fenêtre bloquante, un panneau ou le sélecteur de source couvre
    /// la fenêtre principale : la place de l'image reste vide.
    Covered,
}

/// Colonne des membres en ligne (F183). Le protocole ne donne pas les
/// membres hors ligne : ils n'y sont pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembersView {
    /// « En ligne · {n} ».
    pub title: String,
    /// Membres en ligne, par pseudo.
    pub members: Vec<MemberView>,
}

/// Membre en ligne (F183).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberView {
    /// Utilisateur.
    pub user: UserId,
    /// Pseudo.
    pub name: String,
    /// Initiales et teinte de son avatar (F160).
    pub monogram: Monogram,
    /// « En vocal · {salon} » s'il est dans un salon vocal.
    pub activity: Option<String>,
}
