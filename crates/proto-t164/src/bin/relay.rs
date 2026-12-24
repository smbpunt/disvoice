//! Prototype relay, alone in its process: its processor time is the one of a
//! server.

use std::net::SocketAddr;

use clap::Parser;
use disvoice_proto_t164::relay::{RelaySettings, run};

#[derive(Parser)]
struct Args {
    /// TCP address of the throwaway signaling.
    #[arg(long, default_value = "127.0.0.1:7601")]
    signal: SocketAddr,
    #[command(flatten)]
    relay: RelaySettings,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    run(args.relay, args.signal).await
}
