//! State of the machine during a measure.

/// Load averages of the machine.
pub(super) fn load() -> String {
    std::process::Command::new("sysctl")
        .args(["-n", "vm.loadavg"])
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// Name of the application in front, read with `lsappinfo`.
pub(super) fn front_app() -> String {
    let run = |args: &[&str]| {
        std::process::Command::new("lsappinfo")
            .args(args)
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .unwrap_or_default()
    };
    let front = run(&["front"]);
    // `"Firefox" ASN:… (in front)` then other lines: the quoted name.
    let info = run(&["info", "-only", "name", &front]);
    info.split('"').nth(1).unwrap_or_default().to_owned()
}
