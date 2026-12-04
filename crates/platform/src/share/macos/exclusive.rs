//! Accès exclusif sans verrou ni attente, pour un rappel du système qui ne
//! reçoit qu'une référence partagée (`&self`) mais doit écrire : si un autre
//! appel est déjà dedans, le second renonce au lieu d'attendre.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, Ordering};

/// Valeur accessible en écriture par un seul appel à la fois.
pub(crate) struct Exclusive<T> {
    busy: AtomicBool,
    value: UnsafeCell<T>,
}

// SAFETY: `value` n'est jamais atteinte que dans `try_with`, après avoir pris
// `busy` par un échange atomique : au plus un fil y accède à la fois, et
// l'ordre Acquire/Release publie ses écritures au suivant. `T: Send` suffit
// donc, comme pour un `Mutex<T>`.
unsafe impl<T: Send> Sync for Exclusive<T> {}

impl<T> Exclusive<T> {
    pub(crate) fn new(value: T) -> Self {
        Self {
            busy: AtomicBool::new(false),
            value: UnsafeCell::new(value),
        }
    }

    /// Appelle `body` avec la valeur, sauf si un autre appel la tient
    /// déjà : rend alors `None` sans attendre.
    pub(crate) fn try_with<R>(&self, body: impl FnOnce(&mut T) -> R) -> Option<R> {
        if self
            .busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return None;
        }
        /// Rend la main même si `body` panique.
        struct Release<'a>(&'a AtomicBool);
        impl Drop for Release<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let _release = Release(&self.busy);
        // SAFETY: `busy` est à nous jusqu'au `Drop` de `_release` ; aucune
        // autre référence à `value` n'existe pendant `body`.
        Some(body(unsafe { &mut *self.value.get() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_caller_gives_up_instead_of_waiting() {
        let cell = Exclusive::new(0u32);
        assert_eq!(cell.try_with(|value| *value += 1), Some(()));
        let nested = cell.try_with(|value| {
            *value += 1;
            cell.try_with(|inner| *inner += 100)
        });
        assert_eq!(nested, Some(None));
        assert_eq!(cell.try_with(|value| *value), Some(2));
    }

    #[test]
    fn a_panic_releases_the_value() {
        let cell = Exclusive::new(0u32);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            cell.try_with(|_| panic!("rappel"))
        }));
        assert!(result.is_err());
        assert_eq!(cell.try_with(|value| *value), Some(0));
    }
}
