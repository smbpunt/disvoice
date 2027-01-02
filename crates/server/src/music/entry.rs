//! Entry of a music program (F545): the challenge, the proof of its key, then
//! its first state. It takes the place only once all of it is right.
//!
//! Its attempts are counted apart from those of the members: a program set up
//! wrong does not block the address it shares with its admin.

use std::net::IpAddr;
use std::time::Duration;

use disvoice_protocol::companion::{
    CompanionAuth, CompanionHealth, CompanionRefusal, FromCompanion, ToCompanion,
};
use disvoice_protocol::{Challenge, ErrorCode, PROTOCOL_VERSION};
use tokio::sync::{mpsc, oneshot};

use super::auth::{self, Expected, First};
use super::handle::{Arrival, Dismissal, NoPlace, Program, Serial};
use super::link::{Heard, Link, Lost};
use super::pending::{Ask, MOST_PENDING};
use super::sound::SoundAsk;
use crate::net::{AttemptEvent, Context, internal};
use crate::playback::declared_key;
use crate::random;

/// Time given to the program for each step of its entry.
const STEP_LIMIT: Duration = Duration::from_secs(10);

/// Why a program does not come in.
#[derive(Debug, Clone, Copy, thiserror::Error)]
pub(super) enum Turned {
    /// It is told why.
    #[error("refused: {0:?}")]
    Away(CompanionRefusal),
    /// It is no longer there: a program for which this server is too old
    /// leaves as soon as it reads `hello`, and says so in its own log.
    #[error("it left before proving its key: perhaps this server is too old for it")]
    Gone,
    /// What it sent is not of this protocol, or did not come in time.
    #[error("not a music program")]
    Stranger,
    /// The server stops: nothing is said, it will come back.
    #[error("the server stops")]
    Stopping,
    /// Internal error, already logged.
    #[error("internal error")]
    Internal,
}

impl From<NoPlace> for Turned {
    fn from(reason: NoPlace) -> Self {
        match reason {
            NoPlace::UnknownKey => Turned::Away(CompanionRefusal::UnknownKey),
            NoPlace::Stopping => Turned::Stopping,
        }
    }
}

impl From<Lost> for Turned {
    fn from(_: Lost) -> Self {
        Turned::Gone
    }
}

impl From<ErrorCode> for Turned {
    /// The error is already logged.
    fn from(_: ErrorCode) -> Self {
        Turned::Internal
    }
}

/// A program that took the place.
pub(super) struct Entered {
    pub(super) serial: Serial,
    pub(super) arrival: Arrival,
    /// What the server asks.
    pub(super) asks: mpsc::Receiver<Ask>,
    /// What the voice task asks.
    pub(super) sounds: mpsc::UnboundedReceiver<SoundAsk>,
    /// End of the connection, decided elsewhere.
    pub(super) dismissal: oneshot::Receiver<Dismissal>,
}

/// Runs the entry of a program.
pub(super) async fn enter(
    context: &Context,
    link: &mut Link<'_>,
    ip: IpAddr,
) -> Result<Entered, Turned> {
    let challenge = random::challenge().map_err(internal)?;
    link.send(&ToCompanion::Hello {
        protocol_version: PROTOCOL_VERSION,
        challenge,
    })
    .await?;
    let auth = prove(context, link, (&challenge, ip)).await?;
    link.send(&ToCompanion::Accepted).await?;
    let health = first_state(link).await?;
    install(context, auth, health).await
}

/// Reads the proof of the key and checks it.
async fn prove(
    context: &Context,
    link: &mut Link<'_>,
    (challenge, ip): (&Challenge, IpAddr),
) -> Result<CompanionAuth, Turned> {
    let first = match link.receive_within(STEP_LIMIT).await? {
        Some(Heard::Text(text)) => auth::first(text.as_str()),
        Some(Heard::Binary(_) | Heard::Sign) | None => First::Unreadable,
    };
    // Before any check. One that leaves by itself is not counted.
    if !attempt(context, ip).await? {
        return Err(Turned::Away(CompanionRefusal::TooManyAttempts));
    }
    let auth = match first {
        First::Auth(auth) => *auth,
        First::Outdated => return Err(Turned::Away(CompanionRefusal::UnsupportedVersion)),
        First::Unreadable => return Err(Turned::Stranger),
    };
    let expected = Expected {
        challenge,
        certificate: context.music.certificate(),
        declared: declared_key(context).await?,
    };
    auth::check(&auth, &expected).map_err(Turned::Away)?;
    Ok(auth)
}

/// Counts an attempt of this address; `false`: it made too many.
async fn attempt(context: &Context, ip: IpAddr) -> Result<bool, ErrorCode> {
    let (reply, verdict) = oneshot::channel();
    let event = AttemptEvent::Music { ip, reply };
    context.attempts.send(event).await.map_err(internal)?;
    verdict.await.map_err(internal)
}

/// The state that the program tells as soon as it is accepted.
async fn first_state(link: &mut Link<'_>) -> Result<CompanionHealth, Turned> {
    match link.receive_within(STEP_LIMIT).await? {
        Some(Heard::Text(text)) => match serde_json::from_str(text.as_str()) {
            Ok(FromCompanion::Status(health)) => Ok(health),
            Ok(_) | Err(_) => Err(Turned::Stranger),
        },
        Some(Heard::Binary(_) | Heard::Sign) | None => Err(Turned::Stranger),
    }
}

/// Gives it the place, if its key is still the one declared.
async fn install(
    context: &Context,
    auth: CompanionAuth,
    health: CompanionHealth,
) -> Result<Entered, Turned> {
    let (asks, asked) = mpsc::channel(MOST_PENDING);
    let (sounds, wanted) = mpsc::unbounded_channel();
    let (dismiss, dismissal) = oneshot::channel();
    let program = Program {
        key: auth.public_key,
        version: auth.version,
        health,
        asks,
        sounds,
        dismissal: dismiss,
    };
    let install = async |declared| Ok(context.music.install(declared, program));
    let turn = &context.announcements;
    let installed = turn.in_turn(declared_key(context), install).await?;
    let (serial, arrival) = installed?;
    Ok(Entered {
        serial,
        arrival,
        asks: asked,
        sounds: wanted,
        dismissal,
    })
}
