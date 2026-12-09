//! Icônes du micro et du casque à l'écran : mes boutons (F139) et l'état
//! de chaque participant (F140).

/// Icône du jeu Lucide pour le micro et le casque (F139, F140).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceIcon {
    /// Micro ouvert (`mic`).
    Mic,
    /// Micro barré (`mic-off`).
    MicOff,
    /// Casque ouvert (`headphones`).
    Headphones,
    /// Casque barré (`headphone-off`).
    HeadphoneOff,
}

/// Couleur d'une icône d'état d'un participant (F140).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconTone {
    /// Corail : micro ou casque coupé par l'utilisateur lui-même (R5 des
    /// essais de la V1.4, comme sur la maquette `Appel`).
    SelfMuted,
    /// Rouge : coupé par un admin.
    Danger,
}

/// Icône affichée à droite du nom d'un participant (F140).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParticipantIcon {
    /// Dessin.
    pub icon: VoiceIcon,
    /// Couleur.
    pub tone: IconTone,
}

/// État affiché sous le nom d'un participant dans la vue d'appel (F181) :
/// un seul, le premier vrai dans l'ordre des variantes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallStatus {
    /// « Coupé par un admin » (F108, F109).
    AdminMuted,
    /// « Casque coupé ».
    Deafened,
    /// « Micro coupé ».
    Muted,
    /// « Partage son écran » (F117).
    Sharing,
    /// « Parle » (F25).
    Speaking,
    /// « Vous ».
    You,
    /// « Écoute ».
    Listening,
}

/// Couleur de l'état sous un nom de la vue d'appel (F181).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    /// Accent : il parle.
    Accent,
    /// Rouge : coupé par un admin.
    Danger,
    /// Atténuée : tout le reste.
    Muted,
}

impl CallStatus {
    /// Couleur de cet état : l'accent pour la parole, comme l'anneau, le
    /// rouge pour la coupure par un admin, comme son pictogramme (F140).
    pub fn tone(self) -> StatusTone {
        match self {
            CallStatus::Speaking => StatusTone::Accent,
            CallStatus::AdminMuted => StatusTone::Danger,
            CallStatus::Deafened
            | CallStatus::Muted
            | CallStatus::Sharing
            | CallStatus::You
            | CallStatus::Listening => StatusTone::Muted,
        }
    }
}
