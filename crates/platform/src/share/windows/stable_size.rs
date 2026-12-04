//! Taille de la source suivie seulement une fois stable (règle pure,
//! F121). Redimensionner à la souris la fenêtre partagée change sa taille à
//! chaque image : la suivre aussitôt recréerait textures, processeur vidéo
//! et encodeur, et le décodeur de chaque spectateur, à chaque image. La
//! nouvelle taille n'est donc adoptée qu'inchangée depuis [`SETTLE`] ;
//! entre-temps, l'image est mise à l'échelle dans la taille courante.

use std::time::Duration;

/// Durée pendant laquelle une nouvelle taille doit rester la même.
pub(super) const SETTLE: Duration = Duration::from_millis(500);

/// Taille adoptée, et taille candidate depuis un instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct StableSize {
    adopted: (u32, u32),
    candidate: Option<((u32, u32), Duration)>,
}

impl StableSize {
    pub(super) fn new(size: (u32, u32)) -> Self {
        Self {
            adopted: size,
            candidate: None,
        }
    }

    /// La source fait `size` à l'instant `at` : rend la taille à utiliser.
    pub(super) fn observe(&mut self, size: (u32, u32), at: Duration) -> (u32, u32) {
        if size == self.adopted {
            self.candidate = None;
            return self.adopted;
        }
        match self.candidate {
            Some((candidate, since)) if candidate == size => {
                if at.saturating_sub(since) >= SETTLE {
                    self.adopted = size;
                    self.candidate = None;
                }
            }
            _ => self.candidate = Some((size, at)),
        }
        self.adopted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn a_size_is_adopted_only_once_it_stays_the_same_for_500_ms() {
        let mut size = StableSize::new((800, 600));
        // Redimensionnement à la souris : une taille par image.
        for (step, width) in (801..830).enumerate() {
            let at = ms(step as u64 * 33);
            assert_eq!(size.observe((width, 600), at), (800, 600));
        }
        // La souris s'arrête sur 900 × 700.
        assert_eq!(size.observe((900, 700), ms(1_000)), (800, 600));
        assert_eq!(size.observe((900, 700), ms(1_499)), (800, 600));
        assert_eq!(size.observe((900, 700), ms(1_500)), (900, 700));
        assert_eq!(size.observe((900, 700), ms(1_600)), (900, 700));
    }

    #[test]
    fn going_back_to_the_adopted_size_cancels_the_candidate() {
        let mut size = StableSize::new((800, 600));
        size.observe((900, 700), ms(0));
        assert_eq!(size.observe((800, 600), ms(100)), (800, 600));
        // Le compte repart de zéro.
        size.observe((900, 700), ms(200));
        assert_eq!(size.observe((900, 700), ms(600)), (800, 600));
        assert_eq!(size.observe((900, 700), ms(700)), (900, 700));
    }
}
