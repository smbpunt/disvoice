//! Volume des voix de la barre d'appel (F182) : de 0 à 100 %, appliqué
//! par-dessus le volume de chaque utilisateur (F24). Le modèle fait la
//! multiplication avant de donner les volumes au moteur audio : la chaîne
//! audio ne change pas. Logique pure.

use disvoice_protocol::UserId;
use serde::{Deserialize, Serialize};

use super::audio_prefs::Volumes;
use crate::audio::UserVolume;

/// Volume des voix, en pourcentage, de 0 à 100 % ; 100 % par défaut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub(crate) struct VoiceVolume(u16);

/// Volume des voix au-delà de 100 %.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("volume des voix au-delà de 100 %")]
pub(crate) struct VoiceVolumeOutOfRange;

impl VoiceVolume {
    /// Volume maximal, en pourcentage.
    pub(crate) const MAX_PERCENT: u16 = 100;

    /// Construit un volume ; refuse plus de 100 %.
    pub(crate) fn from_percent(percent: u16) -> Result<Self, VoiceVolumeOutOfRange> {
        if percent <= Self::MAX_PERCENT {
            Ok(Self(percent))
        } else {
            Err(VoiceVolumeOutOfRange)
        }
    }

    /// Valeur en pourcentage.
    pub(crate) fn percent(self) -> u16 {
        self.0
    }

    /// Volume d'un utilisateur une fois le volume des voix appliqué,
    /// arrondi au pourcentage le plus proche.
    pub(crate) fn scale(self, volume: UserVolume) -> UserVolume {
        let product = u32::from(volume.percent()) * u32::from(self.0);
        let percent = (product + 50) / 100;
        // Au plus 200 % × 100 % : toujours dans les bornes d'un volume.
        u16::try_from(percent)
            .ok()
            .and_then(|percent| UserVolume::from_percent(percent).ok())
            .unwrap_or(volume)
    }
}

impl Default for VoiceVolume {
    fn default() -> Self {
        Self(Self::MAX_PERCENT)
    }
}

impl TryFrom<u16> for VoiceVolume {
    type Error = VoiceVolumeOutOfRange;

    fn try_from(percent: u16) -> Result<Self, VoiceVolumeOutOfRange> {
        Self::from_percent(percent)
    }
}

impl From<VoiceVolume> for u16 {
    fn from(volume: VoiceVolume) -> u16 {
        volume.0
    }
}

/// Volumes à donner au moteur audio : celui de chaque utilisateur réglé
/// et de chaque participant présent (`present`), multiplié par le volume
/// des voix. Un volume de 100 % n'est pas transmis : c'est celui que le
/// moteur prend pour un inconnu. Un participant qui arrive est donc
/// atténué dès qu'il est dans `present`.
pub(crate) fn audible_volumes(
    volumes: &Volumes,
    present: &[UserId],
    voice_volume: VoiceVolume,
) -> Volumes {
    volumes
        .keys()
        .chain(present)
        .map(|user| {
            let own = volumes.get(user).copied().unwrap_or_default();
            (*user, voice_volume.scale(own))
        })
        .filter(|(_, volume)| *volume != UserVolume::NORMAL)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    fn volume(percent: u16) -> UserVolume {
        UserVolume::from_percent(percent).unwrap()
    }

    /// F182 : borné à 100 %, 100 % par défaut.
    #[test]
    fn the_voice_volume_is_bounded() {
        assert_eq!(VoiceVolume::default().percent(), 100);
        assert_eq!(VoiceVolume::from_percent(0).unwrap().percent(), 0);
        assert_eq!(VoiceVolume::from_percent(100).unwrap().percent(), 100);
        assert_eq!(VoiceVolume::from_percent(101), Err(VoiceVolumeOutOfRange));
    }

    /// F182 : le volume des voix multiplie celui de chacun.
    #[test]
    fn the_voice_volume_multiplies_each_volume() {
        let half = VoiceVolume::from_percent(50).unwrap();
        assert_eq!(half.scale(volume(150)), volume(75));
        assert_eq!(half.scale(volume(100)), volume(50));
        assert_eq!(half.scale(volume(0)), volume(0));
        let full = VoiceVolume::default();
        assert_eq!(full.scale(volume(200)), volume(200));
        let low = VoiceVolume::from_percent(30).unwrap();
        assert_eq!(low.scale(volume(155)), volume(47));
        let mute = VoiceVolume::from_percent(0).unwrap();
        assert_eq!(mute.scale(volume(200)), volume(0));
    }

    /// F182 : à 100 %, rien ne change ; sinon chaque participant présent
    /// est atténué, réglé ou non.
    #[test]
    fn present_participants_are_scaled() {
        let mut volumes = Volumes::new();
        volumes.insert(user(1), volume(150));
        let present = [user(1), user(2)];
        assert_eq!(
            audible_volumes(&volumes, &present, VoiceVolume::default()),
            volumes
        );
        let half = VoiceVolume::from_percent(50).unwrap();
        let expected: Volumes = [(user(1), volume(75)), (user(2), volume(50))].into();
        assert_eq!(audible_volumes(&volumes, &present, half), expected);
        // 200 % à 50 % : 100 %, le volume par défaut, n'est pas transmis.
        volumes.insert(user(3), volume(200));
        assert!(!audible_volumes(&volumes, &[], half).contains_key(&user(3)));
    }
}
