//! The commands offered after `!` (F529), and the lists they cut (F514).

use disvoice_protocol::{PlaybackMedia, PlaybackState, Role, VoiceLeaveReason};

use super::super::alerts::voice_left;
use super::commands::{chatting, composer, draft, offered, refused, typed};
use super::*;
use crate::app::intent::Field;

/// F514: in a command, `@` and `:` offer nothing.
#[test]
fn a_command_cuts_the_other_lists() {
    let mut rig = chatting(Role::Member);
    typed(&mut rig, "!bonjour @b");
    assert_eq!(offered(&rig), ["@bob"]);
    typed(&mut rig, "!watch @b");
    assert_eq!(offered(&rig), Vec::<String>::new());
    typed(&mut rig, "hop :smi");
    assert!(!offered(&rig).is_empty());
    typed(&mut rig, "!WATCH :smi");
    assert_eq!(offered(&rig), Vec::<String>::new());
    refused(
        &mut rig,
        "!watch @b",
        "Fonctionnalité non disponible sur ce serveur",
    );
}

/// F529: `!` offers what I may do now, each explained, handled with the
/// keyboard as the nicknames are.
#[test]
fn the_list_offers_what_is_allowed() {
    let mut rig = chatting(Role::Member);
    typed(&mut rig, "!");
    assert_eq!(offered(&rig), ["!watch", "!queue"]);
    let first = composer(&rig).suggestions.swap_remove(0);
    let help = "regarder une vidéo ensemble : un lien YouTube";
    assert_eq!((first.help.as_deref(), first.selected), (Some(help), true));
    let mine = current(item(7, PlaybackMedia::Video, ME), PlaybackState::Paused, 0);
    rig.changed(Some(mine));
    let list = [
        "!watch", "!resume", "!seek", "!skip", "!queue", "!speed", "!volume",
    ];
    assert_eq!(offered(&rig), list);
    rig.intent(Intent::ArrowDown(Field::Composer));
    assert!(
        rig.harness
            .intent(Intent::Submit(Field::Composer))
            .is_empty()
    );
    assert_eq!(draft(&rig), "!resume");
    typed(&mut rig, "!v");
    rig.intent(Intent::PickSuggestion(0));
    assert_eq!(draft(&rig), "!volume ");
    typed(&mut rig, "!s");
    rig.intent(Intent::Cancel);
    assert_eq!(offered(&rig), Vec::<String>::new(), "closed by Escape");
    rig.message(voice_left(ME, SALON, VoiceLeaveReason::Left));
    rig.intent(Intent::LeaveVoice);
    typed(&mut rig, "!");
    assert_eq!(offered(&rig), Vec::<String>::new(), "outside voice");
}
