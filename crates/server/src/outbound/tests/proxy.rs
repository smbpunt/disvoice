//! F407: the real connector ignores the proxy variables. The test runs
//! itself again in a child process whose environment points every proxy
//! variable at a local port that counts its connections (setting variables
//! in this process would need `unsafe`).

use std::io::ErrorKind;
use std::net::TcpListener;
use std::process::Command;

use crate::outbound::connect::open_tcp;

/// Set in the child process: the port of the target.
const CHILD: &str = "DISVOICE_PROXY_PROBE_CHILD";

const NAME: &str = "outbound::tests::proxy::the_real_connector_ignores_the_proxy_variables";

#[test]
fn the_real_connector_ignores_the_proxy_variables() {
    if std::env::var_os(CHILD).is_some() {
        child();
        return;
    }
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    proxy.set_nonblocking(true).unwrap();
    let url = format!("http://{}", proxy.local_addr().unwrap());
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args([NAME, "--exact", "--test-threads=1"]);
    for name in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        command.env(name, &url);
    }
    command.env_remove("NO_PROXY").env_remove("no_proxy");
    let output = command.env(CHILD, "1").output().unwrap();
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{report}");
    assert!(report.contains("1 passed"), "{report}");
    let error = proxy.accept().unwrap_err();
    assert_eq!(
        error.kind(),
        ErrorKind::WouldBlock,
        "the proxy got a connection"
    );
}

/// In the child: the connector reaches the second local port asked.
fn child() {
    assert!(std::env::var_os("HTTP_PROXY").is_some());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let target = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = target.local_addr().unwrap();
        let (connected, accepted) = tokio::join!(open_tcp(address), target.accept());
        let connected = connected.unwrap();
        let (accepted, _) = accepted.unwrap();
        assert_eq!(
            accepted.peer_addr().unwrap(),
            connected.local_addr().unwrap()
        );
    });
}
