//! F402, F405: links read into targets; disguised numeric hosts become
//! their address.

use std::net::IpAddr;

use crate::outbound::TargetRefusal;
use crate::outbound::target::{Scheme, Target, TargetHost};

/// F402: refused links, with their cause.
#[test]
fn links_outside_http_and_https_on_their_port_are_refused() {
    let refused = [
        ("ftp://host.example/", TargetRefusal::Scheme),
        ("file:///etc/passwd", TargetRefusal::Scheme),
        ("gopher://host.example/", TargetRefusal::Scheme),
        ("data:text/html,hello", TargetRefusal::Scheme),
        ("javascript:alert(1)", TargetRefusal::Scheme),
        ("http://host.example:8080/", TargetRefusal::Port),
        ("https://host.example:80/", TargetRefusal::Port),
        ("http://host.example:443/", TargetRefusal::Port),
        ("http://a:b@host.example/", TargetRefusal::Credentials),
        ("http://a@host.example/", TargetRefusal::Credentials),
        ("http://:b@host.example/", TargetRefusal::Credentials),
        ("not a link", TargetRefusal::Unparsable),
    ];
    for (link, cause) in refused {
        assert_eq!(Target::parse(link).err(), Some(cause), "{link}");
    }
}

/// F402: accepted links, port absent or written.
#[test]
fn http_on_80_and_https_on_443_are_accepted() {
    for (link, scheme) in [
        ("http://host.example/", Scheme::Http),
        ("http://host.example:80/", Scheme::Http),
        ("https://host.example:443/", Scheme::Https),
        ("HTTPS://Host.Example./path?q=1#frag", Scheme::Https),
    ] {
        let target = Target::parse(link).unwrap();
        assert_eq!(target.scheme(), scheme, "{link}");
        assert_eq!(target.port(), scheme.port());
        assert_eq!(target.host(), &TargetHost::Name("host.example".into()));
        assert_eq!(target.host_header(), "host.example");
    }
    let target = Target::parse("https://host.example/path?q=1#frag").unwrap();
    assert_eq!(target.path_and_query(), "/path?q=1");
}

/// F405: every spelling of 127.0.0.1 and of 169.254.169.254 becomes the
/// address itself, checked by the rule; none stays a name.
#[test]
fn disguised_numeric_hosts_become_their_address() {
    let loopback: IpAddr = "127.0.0.1".parse().unwrap();
    let metadata: IpAddr = "169.254.169.254".parse().unwrap();
    let v6_loopback: IpAddr = "::1".parse().unwrap();
    let mapped_loopback: IpAddr = "::ffff:127.0.0.1".parse().unwrap();
    let mapped_metadata: IpAddr = "::ffff:169.254.169.254".parse().unwrap();
    let cases = [
        ("2130706433", loopback),
        ("0x7f000001", loopback),
        ("0177.0.0.1", loopback),
        ("127.1", loopback),
        ("0x7f.0.0.1", loopback),
        ("127.0.0.1.", loopback),
        ("017700000001", loopback),
        ("0x7F.1", loopback),
        ("%31%32%37.0.0.1", loopback),
        ("[::ffff:127.0.0.1]", mapped_loopback),
        ("[::ffff:7f00:1]", mapped_loopback),
        ("[::1]", v6_loopback),
        ("[0:0:0:0:0:0:0:1]", v6_loopback),
        ("2852039166", metadata),
        ("0xa9fea9fe", metadata),
        ("0251.0376.0251.0376", metadata),
        ("169.254.43518", metadata),
        ("0xa9.0xfe.0xa9.0xfe", metadata),
        ("[::ffff:169.254.169.254]", mapped_metadata),
        ("[::ffff:a9fe:a9fe]", mapped_metadata),
    ];
    for (host, address) in cases {
        let target = Target::parse(&format!("http://{host}/")).unwrap();
        assert_eq!(target.host(), &TargetHost::Address(address), "{host}");
        assert!(crate::outbound::address::is_refused(address, &[]), "{host}");
    }
}

/// F402: the `Host` header of an IPv6 link has its brackets.
#[test]
fn the_host_header_of_an_ipv6_has_brackets() {
    let target = Target::parse("http://[2a00:1450:4007::1]/").unwrap();
    assert_eq!(target.host_header(), "[2a00:1450:4007::1]");
}
