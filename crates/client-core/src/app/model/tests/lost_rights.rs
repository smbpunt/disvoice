//! A right of a channel taken away while I use it, then given back (F605,
//! F607): the composer replaced by its reason and the draft found again,
//! reacting without writing, the displayed channel that closes, no channel.

use crate::state::Role;
use disvoice_protocol::{
    ChannelAction, ChannelInfo, ErrorCode, OwnReaction, ServerMessage, VoiceLeaveReason,
};

use super::alerts::voice_left;
use super::attach::{attach, files, notice, prepared, requests as preparations, set_list};
use super::direct::{BOB_PLACE, listed, open, with_bob};
use super::message_menu::offered;
use super::pins::refuse;
use super::reactions::{chat, emoji, harness, react, reaction, requests};
use super::{ANNONCES, DISCUSSION, Harness, ME, SALON, channel, message_id};
use crate::app::command::Purpose;
use crate::app::intent::{Field, Intent, ReactIntent, ReplyIntent};
use crate::app::view::CenterView;
use crate::app::view::MessageAction::{CopyText, Delete, Edit, React, Reply};
use crate::i18n::{ChatText, Lang, NoticeKind};
use crate::servers::ServerId;

const SERVER: ServerId = ServerId(1);
/// Messages of the displayed channel: bob's, then mine.
const HIS: u64 = 10;
const MINE: u64 = 11;
const READ_ONLY: &str = "Vous ne pouvez pas écrire dans ce canal.";

fn shown() -> Harness {
    let harness = harness(Role::Member, vec![reaction("👍", 1, OwnReaction::None)]);
    let ids: Vec<u64> = chat(&harness).messages.iter().map(|m| m.id.get()).collect();
    assert_eq!(ids, [HIS, MINE]);
    harness
}

fn types(harness: &mut Harness, text: &str) {
    harness.intent(Intent::Edit(Field::Composer, text.into()));
}

/// What replaces the composer, if anything.
fn closed(harness: &Harness) -> Option<String> {
    let closed = chat(harness).closed;
    closed.map(|closed| {
        assert_eq!(closed.unblock, None);
        closed.text
    })
}

/// The channels are now those that `seen` keeps.
fn keep(harness: &mut Harness, all: &[ChannelInfo], seen: &[u64]) {
    let kept = |info: &&ChannelInfo| seen.contains(&info.id.get());
    let channels = all.iter().filter(kept).cloned().collect();
    let categories = harness.states.servers[&SERVER].categories().to_vec();
    harness.message(
        SERVER,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    );
}

fn all(harness: &Harness) -> Vec<ChannelInfo> {
    harness.states.servers[&SERVER].channels().to_vec()
}

/// F605, F607: « Écrire » taken away, the reason replaces the composer at once;
/// given back, the text, its file and its reply are where I left them.
#[test]
fn a_draft_waits_behind_the_reason_until_i_may_write_again() {
    let mut harness = shown();
    let asked = preparations(&harness.intent(attach(&["/docs/a.pdf"])));
    prepared(&mut harness, &asked[0], 2048);
    harness.intent(Intent::Reply(ReplyIntent::Start(message_id(HIS))));
    types(&mut harness, "à moitié écrit");
    let before = chat(&harness).composer;
    assert!(before.reply.is_some() && before.files.draft.len() == 1);
    assert_eq!(closed(&harness), None);

    set_list(&mut harness, ChannelAction::Write, false);
    assert_eq!(closed(&harness).as_deref(), Some(READ_ONLY));
    assert!(harness.intent(Intent::SendDraft).is_empty());
    let said = notice(&harness);
    assert_eq!(
        said.as_deref(),
        Some("Message non envoyé : Vous ne pouvez pas écrire ici")
    );

    set_list(&mut harness, ChannelAction::Write, true);
    assert_eq!(closed(&harness), None);
    let after = chat(&harness).composer;
    assert_eq!(after.draft.text, "à moitié écrit");
    assert_eq!(after.reply, before.reply);
    assert_eq!(files(&harness).len(), 1);
}

/// F607: a correction in progress waits like a draft.
#[test]
fn a_correction_waits_too() {
    let mut harness = shown();
    harness.intent(Intent::StartEdit(message_id(MINE)));
    types(&mut harness, "corrigé");
    set_list(&mut harness, ChannelAction::Write, false);
    assert!(harness.intent(Intent::SendDraft).is_empty());
    set_list(&mut harness, ChannelAction::Write, true);
    let composer = chat(&harness).composer;
    assert!(composer.editing);
    assert_eq!(composer.draft.text, "corrigé");
}

/// F605: without « Écrire », one still reacts, and deletes one's own; without
/// « Réagir », one still writes, and takes one's own reaction back.
#[test]
fn writing_and_reacting_are_two_rights() {
    let mut harness = shown();
    set_list(&mut harness, ChannelAction::Write, false);
    assert_eq!(offered(&mut harness, HIS), [React, CopyText]);
    assert_eq!(offered(&mut harness, MINE), [React, CopyText, Delete]);
    react(&mut harness, ReactIntent::OpenForMessage(message_id(HIS)));
    assert!(chat(&harness).picker.is_some(), "above the reason");
    let sent = react(&mut harness, ReactIntent::Pick(emoji("🎉")));
    assert_eq!(requests(&sent).len(), 1);

    set_list(&mut harness, ChannelAction::Write, true);
    set_list(&mut harness, ChannelAction::React, false);
    assert_eq!(closed(&harness), None);
    assert_eq!(offered(&mut harness, HIS), [Reply, CopyText]);
    assert_eq!(offered(&mut harness, MINE), [Reply, Edit, CopyText, Delete]);
    let toggle = || ReactIntent::Toggle(message_id(HIS), emoji("👍"));
    assert!(react(&mut harness, toggle()).is_empty());
    set_list(&mut harness, ChannelAction::React, true);
    assert_eq!(requests(&react(&mut harness, toggle())).len(), 1);
}

/// F607: the emoji picker closes with the right that opened it, and only with
/// that one.
#[test]
fn the_emoji_picker_closes_with_its_right() {
    let message = || ReactIntent::OpenForMessage(message_id(HIS));
    let cases = [
        (ReactIntent::OpenForDraft, ChannelAction::Write, false),
        (ReactIntent::OpenForDraft, ChannelAction::React, true),
        (message(), ChannelAction::Write, true),
        (message(), ChannelAction::React, false),
    ];
    for (open, lost, stays) in cases {
        let mut harness = shown();
        react(&mut harness, open);
        assert!(chat(&harness).picker.is_some());
        set_list(&mut harness, lost, false);
        assert_eq!(chat(&harness).picker.is_some(), stays, "{open:?} {lost:?}");
    }
}

/// F605, X241: « Envoyer des fichiers » taken away, the composer stays; the
/// button that attaches goes and comes back.
#[test]
fn the_attach_button_follows_its_right() {
    let mut harness = shown();
    let attaches = |harness: &Harness| chat(harness).composer.files.attach.is_some();
    assert!(attaches(&harness));
    set_list(&mut harness, ChannelAction::SendFiles, false);
    assert!(!attaches(&harness) && closed(&harness).is_none());
    set_list(&mut harness, ChannelAction::SendFiles, true);
    assert!(attaches(&harness));
}

/// F607: the right goes while the request is on its way: the refusal speaks of
/// the right, not of the admins.
#[test]
fn a_refusal_on_the_way_gives_the_true_reason() {
    for (purpose, said) in [
        (
            Purpose::Edit,
            "Modification impossible : Vous ne pouvez pas écrire ici",
        ),
        (
            Purpose::React,
            "Réaction refusée : Vous ne pouvez pas réagir ici",
        ),
    ] {
        let mut harness = shown();
        refuse(&mut harness, purpose, ErrorCode::Forbidden);
        assert_eq!(notice(&harness).as_deref(), Some(said));
    }
}

/// F607: the channel I read closes: the first one I see opens and the banner
/// says so; seen again, its draft is there.
#[test]
fn the_channel_i_read_closes() {
    let mut harness = shown();
    let channels = all(&harness);
    types(&mut harness, "pour plus tard");
    keep(&mut harness, &channels, &[DISCUSSION, SALON]);
    assert_eq!(chat(&harness).id, channel(DISCUSSION));
    assert_eq!(chat(&harness).composer.draft.text, "");
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Vous ne voyez plus le canal « annonces » de « Un »")
    );
    let shown_notice = harness.view().notice.expect("a banner");
    assert_eq!(shown_notice.kind, NoticeKind::Information);

    keep(&mut harness, &channels, &[ANNONCES, DISCUSSION, SALON]);
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert_eq!(chat(&harness).composer.draft.text, "pour plus tard");
}

/// F607: a channel that I do not read closes without a word.
#[test]
fn another_channel_closes_silently() {
    let mut harness = shown();
    let channels = all(&harness);
    keep(&mut harness, &channels, &[ANNONCES, SALON]);
    assert_eq!(chat(&harness).id, channel(ANNONCES));
    assert_eq!(notice(&harness), None);
}

/// F607: the voice channel where I am is also the one I read: one banner, the
/// one that says I left its voice.
#[test]
fn a_voice_channel_that_closes_says_it_once() {
    let mut harness = super::alerts::in_salon(Role::Member);
    harness.intent(Intent::SelectChannel(channel(SALON)));
    let channels = all(&harness);
    keep(&mut harness, &channels, &[ANNONCES, DISCUSSION]);
    harness.states.voice = None;
    harness.message(SERVER, voice_left(ME, SALON, VoiceLeaveReason::Restricted));
    let left = "Vous ne voyez plus le canal « salon » de « Un » : vous avez quitté son vocal";
    assert_eq!(notice(&harness).as_deref(), Some(left));
    harness.close_notice();
    assert_eq!(notice(&harness), None, "nothing under it");
}

/// F607, X215: no channel left, the sentence; one opens, it is shown. My
/// conversations stay reachable meanwhile.
#[test]
fn no_channel_is_open_to_me() {
    let mut harness = listed(vec![with_bob(2_000, false)]);
    let channels = all(&harness);
    keep(&mut harness, &channels, &[]);
    assert_eq!(harness.server_view().center, CenterView::NoChannel);
    assert_eq!(
        ChatText::NoChannel.text(Lang::Fr),
        "Aucun canal ne vous est ouvert pour l'instant."
    );
    open(&mut harness, BOB_PLACE);
    assert_eq!(chat(&harness).id.get(), BOB_PLACE);
    keep(&mut harness, &channels, &[DISCUSSION]);
    assert_eq!(chat(&harness).id.get(), BOB_PLACE, "nothing moves me");

    let mut harness = shown();
    let channels = all(&harness);
    keep(&mut harness, &channels, &[]);
    assert_eq!(harness.server_view().center, CenterView::NoChannel);
    keep(&mut harness, &channels, &[DISCUSSION]);
    assert_eq!(chat(&harness).id, channel(DISCUSSION));
}
