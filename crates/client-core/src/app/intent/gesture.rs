//! The two gestures of the lists (F568 to F570): the name changed in place
//! by its pencil, and what is taken away by two presses. The view says what
//! was pressed; the model decides.

use super::super::arming::ArmTarget;
use super::super::inline_edit::EditTarget;

/// Action on a pencil, a trash, or what asks twice like it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GestureIntent {
    /// The pencil: the name becomes a field, its text selected (F568).
    EditName(EditTarget),
    /// Press out of the field of this name: saves it, or gives it up if it
    /// is invalid or refused. Without effect once another field is open.
    LeaveName(EditTarget),
    /// Press on a trash, a menu entry or a named button: arms it, then
    /// confirms (F569, F570).
    Arm(ArmTarget),
    /// Press elsewhere than on what waits: back to normal. Without effect if
    /// something else waits.
    Disarm(ArmTarget),
}
