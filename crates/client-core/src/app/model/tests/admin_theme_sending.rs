//! The theme given to a server or removed (F506, F507), without a network:
//! what is sent, in which order, and what is said and kept after each answer.

use disvoice_protocol::{
    ClientMessage, ErrorCode, QuotaScope, ThemeRequest, UploadContent, UploadId, UploadTarget,
};

use super::Harness;
use super::admin_theme::{accept, act, arrive, choose, notice, offer, open, tab};
use super::server_theme::{UN, announce, give, of_themes, on_un, toggle_ignored};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{SendId, ServerThemeIntent};
use crate::app::model::transfers::TransferEvent;
use crate::app::themes::import::PreparedTheme;
use crate::app::themes::samples::{given, prepared, theme_id};
use crate::app::view::ThemeNoticeTone;
use crate::i18n::TransferWhy;
use crate::servers::RequestError;

pub(super) fn upload_id(seed: u64) -> UploadId {
    UploadId::new(seed).unwrap()
}

/// An image is sent, and nothing else; its send.
#[track_caller]
pub(super) fn uploaded(commands: &[Command]) -> SendId {
    match commands {
        [Command::Upload(order)] => {
            assert_eq!(order.target, UploadTarget::ThemeBackground);
            assert!(matches!(
                order.spec.content,
                UploadContent::Background { .. }
            ));
            assert!(order.thumbnail.is_none());
            order.send
        }
        other => panic!("an upload expected: {other:?}"),
    }
}

/// The theme of "Un" is asked to change, and nothing else; the request.
#[track_caller]
fn asked(commands: &[Command]) -> (ThemeRequest, Purpose) {
    match commands {
        [
            Command::Request {
                server: UN,
                message: ClientMessage::Theme(request),
                purpose: purpose @ Purpose::ServerTheme(_),
            },
        ] => (request.clone(), purpose.clone()),
        other => panic!("a request expected: {other:?}"),
    }
}

/// `set_server_theme` with this image; its purpose.
#[track_caller]
pub(super) fn set(commands: &[Command], image: Option<UploadId>) -> Purpose {
    let (request, purpose) = asked(commands);
    let ThemeRequest::SetServerTheme { values, background } = request else {
        panic!("{request:?}");
    };
    assert!(values.as_str().contains("name = "));
    assert_eq!(background, image);
    purpose
}

fn transfer(harness: &mut Harness, event: TransferEvent) -> Vec<Command> {
    let mut commands = harness.model.transfer_event(event, &harness.states);
    commands.extend(harness.settle_themes());
    commands
}

/// The server grants the upload `id` to this send, then receives it.
pub(super) fn receive(harness: &mut Harness, send: SendId, id: UploadId) -> Vec<Command> {
    let begun = TransferEvent::Begun {
        server: UN,
        send,
        index: 0,
        upload: id,
    };
    assert!(transfer(harness, begun).is_empty());
    transfer(harness, TransferEvent::Sent { send, index: 0 })
}

fn failed(harness: &mut Harness, send: SendId, why: TransferWhy) -> Vec<Command> {
    let event = TransferEvent::UploadFailed {
        send,
        index: 0,
        why,
    };
    transfer(harness, event)
}

pub(super) fn answer(
    harness: &mut Harness,
    purpose: Purpose,
    result: Result<(), RequestError>,
) -> Vec<Command> {
    let mut commands = harness
        .model
        .request_answered(UN, purpose, result, &harness.states);
    commands.extend(harness.settle_themes());
    commands
}

pub(super) fn refused(code: ErrorCode) -> Result<(), RequestError> {
    Err(RequestError::Rejected(code))
}

fn quota() -> ErrorCode {
    ErrorCode::StorageQuotaReached {
        scope: QuotaScope::Server,
    }
}

/// F506: without an image, one request; the answer applies nothing by itself,
/// the announcement does.
#[test]
fn a_theme_without_an_image_is_one_request() {
    let mut harness = on_un();
    open(&mut harness);
    offer(&mut harness, "Alpha", None);
    let commands = accept(&mut harness);
    let purpose = set(&commands, None);
    let sending = tab(&harness).unwrap();
    assert!(!sending.choosable && sending.preview.is_some());
    assert_eq!(sending.notice.unwrap().dismiss, None);
    assert!(act(&mut harness, ServerThemeIntent::Send).is_empty());
    let second = ServerThemeIntent::Choose(UN, "autre.toml".into());
    assert!(act(&mut harness, second).is_empty(), "one at a time");

    assert!(answer(&mut harness, purpose, Ok(())).is_empty());
    let said = notice(&harness);
    assert_eq!(said.tone, ThemeNoticeTone::Plain);
    assert!(said.text.contains("Alpha"));
    announce(&mut harness, UN, Some(theme_id(1)));
    let place = tab(&harness).unwrap();
    assert!(place.current.contains("Alpha"), "before the server says it");
    assert!(place.preview.is_some() && place.remove.is_some());
}

/// F506, F507: with an image, `begin_upload` and its bytes first, then the
/// request that names it.
#[test]
fn an_image_goes_before_its_theme() {
    let mut harness = on_un();
    open(&mut harness);
    offer(&mut harness, "Alpha", Some("fond.png"));
    let commands = accept(&mut harness);
    let send = uploaded(&commands);
    let commands = receive(&mut harness, send, upload_id(1));
    let purpose = set(&commands, Some(upload_id(1)));
    // The announcement may come before the answer.
    announce(&mut harness, UN, Some(theme_id(1)));
    assert!(answer(&mut harness, purpose, Ok(())).is_empty());
    let place = tab(&harness).unwrap();
    assert!(place.current.contains("Alpha"));
    assert!(place.preview.unwrap().picture.is_some());
    // Another admin gives theirs: ours is no longer in place.
    announce(&mut harness, UN, Some(theme_id(2)));
    let other = tab(&harness).unwrap();
    assert_eq!((other.preview, other.notice), (None, None));
}

/// F507: each refusal is said, with "Try again"; the image the server keeps is
/// not sent twice, the one it no longer has is.
#[test]
fn a_refusal_is_said_and_can_be_retried() {
    let kept = [
        ErrorCode::InvalidTheme,
        quota(),
        ErrorCode::BackgroundTooLarge,
    ];
    let gone = [ErrorCode::NotAnImage, ErrorCode::UnknownUpload];
    let mut said = std::collections::HashSet::new();
    let codes = kept.into_iter().map(|code| (code, true));
    let codes = codes.chain(gone.into_iter().map(|code| (code, false)));
    for (code, kept) in codes {
        let mut harness = on_un();
        open(&mut harness);
        offer(&mut harness, "Alpha", Some("fond.png"));
        let commands = accept(&mut harness);
        let send = uploaded(&commands);
        let commands = receive(&mut harness, send, upload_id(1));
        let purpose = set(&commands, Some(upload_id(1)));
        assert!(answer(&mut harness, purpose, refused(code.clone())).is_empty());
        let notice = notice(&harness);
        assert_eq!(notice.tone, ThemeNoticeTone::Failure, "{code:?}");
        assert_eq!(notice.accept.unwrap().label, "Réessayer");
        assert!(said.insert(notice.text));
        let again = accept(&mut harness);
        if kept {
            set(&again, Some(upload_id(1)));
        } else {
            uploaded(&again);
        }
    }
}

/// An image not received whole is cancelled at the server, and sent again.
#[test]
fn a_cut_upload_starts_again() {
    let mut harness = on_un();
    open(&mut harness);
    offer(&mut harness, "Alpha", Some("fond.png"));
    let commands = accept(&mut harness);
    let send = uploaded(&commands);
    let begun = TransferEvent::Begun {
        server: UN,
        send,
        index: 0,
        upload: upload_id(1),
    };
    transfer(&mut harness, begun);
    let commands = failed(&mut harness, send, TransferWhy::Network);
    assert!(
        matches!(commands.as_slice(), [Command::CancelUploads { server: UN, uploads, .. }]
            if *uploads == [upload_id(1)]),
        "{commands:?}"
    );
    assert!(notice(&harness).text.contains("coupée"));
    let again = accept(&mut harness);
    assert_ne!(uploaded(&again), send);
}

/// The current image counts until it is replaced: refused for want of room, the
/// theme waits while the one in place is removed, then goes.
#[test]
fn a_reached_quota_is_freed_by_removing_first() {
    let mut harness = on_un();
    open(&mut harness);
    give(&mut harness, UN, &given(1, None));
    offer(&mut harness, "Alpha", Some("fond.png"));
    let commands = accept(&mut harness);
    let send = uploaded(&commands);
    failed(&mut harness, send, TransferWhy::Refused(quota()));
    assert!(notice(&harness).text.contains("retirez-le d'abord"));

    act(&mut harness, ServerThemeIntent::Remove);
    let commands = accept(&mut harness);
    let (request, purpose) = asked(&commands);
    assert_eq!(request, ThemeRequest::RemoveServerTheme);
    assert!(answer(&mut harness, purpose, Ok(())).is_empty());
    announce(&mut harness, UN, None);
    let said = notice(&harness);
    assert_eq!(said.tone, ThemeNoticeTone::Plain, "no longer refused");
    assert!(said.text.contains("Alpha"));
    uploaded(&accept(&mut harness));
}

/// F506: a removal refused or given up changes nothing.
#[test]
fn a_refused_removal_is_said() {
    let mut harness = on_un();
    open(&mut harness);
    give(&mut harness, UN, &given(1, None));
    assert!(act(&mut harness, ServerThemeIntent::ConfirmRemove).is_empty());
    act(&mut harness, ServerThemeIntent::Remove);
    act(&mut harness, ServerThemeIntent::Dismiss);
    assert!(act(&mut harness, ServerThemeIntent::ConfirmRemove).is_empty());

    act(&mut harness, ServerThemeIntent::Remove);
    let commands = accept(&mut harness);
    let (_, purpose) = asked(&commands);
    assert!(answer(&mut harness, purpose, refused(ErrorCode::Forbidden)).is_empty());
    let said = notice(&harness);
    assert_eq!(said.tone, ThemeNoticeTone::Failure);
    assert!(said.text.contains("plus admin"), "{}", said.text);
    harness.intent(said.give_up);
    let place = tab(&harness).unwrap();
    assert!(place.notice.is_none() && place.remove.is_some());
}

/// F510: an admin who ignores the themes of the servers still sees the one
/// they have just given, and is asked nothing for it.
#[test]
fn a_theme_just_given_is_shown_even_if_ignored() {
    let mut harness = on_un();
    toggle_ignored(&mut harness);
    open(&mut harness);
    let ticket = choose(&mut harness, UN);
    let theme = PreparedTheme::clone(&prepared("Alpha", Some("fond.png")));
    arrive(&mut harness, ticket, Ok(theme));
    let commands = accept(&mut harness);
    let send = uploaded(&commands);
    let commands = receive(&mut harness, send, upload_id(1));
    let purpose = set(&commands, Some(upload_id(1)));
    answer(&mut harness, purpose, Ok(()));
    assert!(of_themes(announce(&mut harness, UN, Some(theme_id(1)))).is_empty());
    let place = tab(&harness).unwrap();
    assert!(place.current.contains("Alpha"));
    assert!(place.preview.unwrap().picture.is_some());
    assert_eq!(harness.view().theme.name.as_str(), "Dark");
}

/// Another admin gives or removes a theme before the answer to mine: nothing
/// says any more that mine is in place.
#[test]
fn a_theme_replaced_at_once_is_not_said_in_place() {
    for last in [Some(theme_id(2)), None] {
        let mut harness = on_un();
        toggle_ignored(&mut harness);
        open(&mut harness);
        offer(&mut harness, "Alpha", None);
        let commands = accept(&mut harness);
        let purpose = set(&commands, None);
        announce(&mut harness, UN, Some(theme_id(1)));
        announce(&mut harness, UN, last);
        answer(&mut harness, purpose, Ok(()));
        let place = tab(&harness).unwrap();
        assert_eq!((place.notice, place.preview), (None, None), "{last:?}");
        assert!(!place.current.contains("Alpha"));
    }
}
