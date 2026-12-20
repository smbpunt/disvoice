use super::*;
use ModifierKey::{Control, Shift};

fn run(steps: &[&[ModifierKey]]) -> ChordStep {
    let mut chord = Chord::Free;
    let mut last = ChordStep::Pending(chord);
    for held in steps {
        last = chord.next(held);
        if let ChordStep::Pending(next) = last {
            chord = next;
        }
    }
    last
}

/// F100: a modifier alone is kept on its release; two
/// modifiers, even released one after the other, are refused.
#[test]
fn a_lone_modifier_is_chosen_on_release_and_a_chord_is_refused() {
    assert_eq!(run(&[&[Control], &[]]), ChordStep::Chosen(Control));
    assert_eq!(
        run(&[&[Control]]),
        ChordStep::Pending(Chord::Single(Control))
    );
    assert_eq!(
        run(&[&[Control], &[Control, Shift], &[Control], &[]]),
        ChordStep::Refused
    );
    assert_eq!(run(&[&[Control], &[Shift], &[]]), ChordStep::Refused);
    assert_eq!(run(&[&[]]), ChordStep::Pending(Chord::Free));
}
