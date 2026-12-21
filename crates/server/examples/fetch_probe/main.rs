//! T140 throwaway prototype: outbound loading for link previews (V1.9).
//! Never merged. `cargo run --release -p disvoice-server --example fetch_probe -- <a|b|c|d-parse|d-real|e|f|all>`.

mod alloc;
mod cases_abc;
mod cases_e;
mod cases_f;
mod fake;
mod net;
mod page;
mod picture;
mod queue;
mod real;
mod rule;

#[global_allocator]
static GLOBAL: alloc::Counting = alloc::Counting;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let what = std::env::args().nth(1).unwrap_or_else(|| "all".into());
    let all = what == "all";
    if all || what == "a" {
        cases_abc::a().await;
    }
    if all || what == "b" {
        cases_abc::b().await;
    }
    if all || what == "c" {
        cases_abc::c().await;
    }
    if all || what == "d-parse" {
        page::hostile();
    }
    if what == "d-real" {
        real::run().await;
    }
    if what == "d-fake" {
        real::fake_rehearsal().await;
    }
    if all || what == "e" {
        cases_e::run();
    }
    if all || what == "f" {
        cases_f::run().await;
    }
}
