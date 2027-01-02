//! Connection to the server (F545): opened by the program, which proves its
//! key, serves the requests, and comes back when it is lost.

use std::convert::Infallible;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::companion::CompanionVersion;
use tokio::time::{Instant, sleep, timeout};

use crate::extractor::Extractor;
use crate::key::CompanionKey;
use crate::settings::ServerAddress;
use crate::sounds::Sounds;

mod backoff;
mod connection;
mod serve;
mod streams;
mod tls;

pub use backoff::Delays;

use backoff::Backoff;
use connection::{Connection, LinkError, Trouble};

/// Longest wait to be connected and accepted.
const CONNECT_LIMIT: Duration = Duration::from_secs(20);

/// The server, and how to reach it.
#[derive(Debug)]
pub struct Link {
    /// Its address.
    pub address: ServerAddress,
    /// Key of the program.
    pub key: CompanionKey,
    /// Delays; the defaults everywhere but in the tests.
    pub delays: Delays,
}

impl Link {
    /// Serves the server for ever. Replaced by another program with the same
    /// key, it stays idle: if it stopped, Docker would start it again, and
    /// the two would chase each other without end.
    ///
    /// Meanwhile, the sounds nobody uses any more are removed, connected or
    /// not (F551).
    pub async fn run<E: Extractor>(&self, sounds: &Arc<Sounds<E>>) -> Infallible {
        tokio::select! {
            never = self.stay(sounds) => never,
            never = sounds.tidy() => never,
        }
    }

    async fn stay<E: Extractor>(&self, sounds: &Arc<Sounds<E>>) -> Infallible {
        let mut backoff = Backoff::default();
        // What the log said last: a server stopped for the night, or a side
        // to update, is said once and does not fill it.
        let mut said = None;
        loop {
            let (error, lasted) = self.once(sounds).await;
            if let Some(lasted) = lasted {
                backoff.connected(lasted, &self.delays);
                said = None;
            }
            let trouble = error.trouble();
            let news = said.replace(trouble) != Some(trouble);
            let wait = match trouble {
                Trouble::Replaced => {
                    tracing::warn!("{error}: idle until this program is restarted");
                    std::future::pending().await
                }
                Trouble::OldServer | Trouble::OldProgram => {
                    if news {
                        tracing::warn!("{error}; trying again by itself until then");
                    }
                    backoff.after_refusal(&self.delays)
                }
                Trouble::Refused => {
                    let wait = backoff.after_refusal(&self.delays);
                    tracing::warn!("{error}; next try in {} s", wait.as_secs());
                    wait
                }
                Trouble::Unreached => {
                    if news {
                        tracing::warn!("server not reached, trying again until it is: {error}");
                    }
                    backoff.after_loss(&self.delays)
                }
            };
            sleep(wait).await;
        }
    }

    /// One connection, to its end; how long it lasted if it was accepted.
    async fn once<E: Extractor>(&self, sounds: &Arc<Sounds<E>>) -> (LinkError, Option<Duration>) {
        let connecting = async {
            let mut connection = Connection::open(&self.address).await?;
            connection.authenticate(&self.key).await?;
            Ok(connection)
        };
        let mut connection = match timeout(CONNECT_LIMIT, connecting).await {
            Ok(Ok(connection)) => connection,
            Ok(Err(error)) => return (error, None),
            Err(_) => return (LinkError::Silent, None),
        };
        tracing::info!("accepted by the server");
        let accepted = Instant::now();
        let Err(error) = serve::serve(&mut connection, sounds, &self.delays).await;
        (error, Some(accepted.elapsed()))
    }
}

/// Version of this program, told to the server.
fn version() -> io::Result<CompanionVersion> {
    CompanionVersion::new(env!("CARGO_PKG_VERSION")).map_err(io::Error::other)
}
