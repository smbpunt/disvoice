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
    /// Gris : coupé par l'utilisateur lui-même.
    Muted,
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
