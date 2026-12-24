//! Load side of the T164 measurements.

use clap::{Parser, Subcommand};
use disvoice_proto_t164::scenarios::{audio, load, slow, switch, uplink};

#[derive(Parser)]
struct Args {
    #[command(subcommand)]
    scenario: Scenario,
}

#[derive(Subcommand)]
enum Scenario {
    /// Voice alone.
    Audio(audio::Args),
    /// (a) Webcams and shares.
    Load(load::Args),
    /// (b) Tracks, version and source changes.
    Switch(switch::Args),
    /// (c) Upstream link.
    Uplink(uplink::Args),
    /// (d) Slow viewer.
    Slow(slow::Args),
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    match Args::parse().scenario {
        Scenario::Audio(args) => audio::run(args).await,
        Scenario::Load(args) => load::run(args).await,
        Scenario::Switch(args) => switch::run(args).await,
        Scenario::Uplink(args) => uplink::run(args).await,
        Scenario::Slow(args) => slow::run(args).await,
    }
}
