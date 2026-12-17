//! F269: what "Show in folder" runs, for each system, without running it.

use std::path::Path;

use super::*;

const BOTH: OnDisk = OnDisk {
    file: true,
    folder: true,
};
const FOLDER_ONLY: OnDisk = OnDisk {
    file: false,
    folder: true,
};

fn written(system: DesktopSystem, path: &str) -> Written {
    Written::of(system, Path::new(path)).expect("absolute path")
}

fn plain(text: &str) -> Arg {
    Arg::Plain(text.to_owned())
}

/// macOS: Finder shows the file selected (`open -R`), and if that fails
/// its folder, itself selected.
#[test]
fn macos_reveals_the_file_then_its_folder() {
    let path = "/Users/b/Downloads/notes.pdf";
    let launches = plan(
        DesktopSystem::MacOs,
        &written(DesktopSystem::MacOs, path),
        BOTH,
    );
    assert_eq!(
        launches,
        [
            Launch {
                program: "open",
                args: vec![plain("-R"), plain(path)],
                status: ExitStatus::Meaningful,
            },
            Launch {
                program: "open",
                args: vec![plain("-R"), plain("/Users/b/Downloads")],
                status: ExitStatus::Meaningful,
            },
        ]
    );
}

/// Windows: File Explorer selects the file, the path quoted after
/// `/select,` on the command line as it is (Explorer splits on commas);
/// its exit status says nothing.
#[test]
fn windows_selects_the_file_then_opens_its_folder() {
    let path = r"C:\Users\b\Downloads\notes, v2.pdf";
    let system = DesktopSystem::Windows;
    let launches = plan(system, &written(system, path), BOTH);
    assert_eq!(
        launches,
        [
            Launch {
                program: "explorer.exe",
                args: vec![Arg::Verbatim(
                    r#"/select,"C:\Users\b\Downloads\notes, v2.pdf""#.to_owned()
                )],
                status: ExitStatus::Ignored,
            },
            Launch {
                program: "explorer.exe",
                args: vec![Arg::Verbatim(r#""C:\Users\b\Downloads""#.to_owned())],
                status: ExitStatus::Ignored,
            },
        ]
    );
}

/// Linux: no selection, the folder opens in the desktop's file manager.
#[test]
fn other_systems_open_the_folder() {
    let system = DesktopSystem::Other;
    let launches = plan(system, &written(system, "/home/b/Downloads/a.txt"), BOTH);
    assert_eq!(
        launches,
        [Launch {
            program: "xdg-open",
            args: vec![plain("/home/b/Downloads")],
            status: ExitStatus::Meaningful,
        }]
    );
}

/// The file is gone (moved, deleted): its folder only; the folder gone
/// too: nothing runs.
#[test]
fn a_missing_file_falls_back_to_its_folder_then_to_nothing() {
    for (system, path) in [
        (DesktopSystem::MacOs, "/Users/b/Downloads/a.txt"),
        (DesktopSystem::Windows, r"C:\Users\b\Downloads\a.txt"),
        (DesktopSystem::Other, "/home/b/Downloads/a.txt"),
    ] {
        let written = written(system, path);
        let launches = plan(system, &written, FOLDER_ONLY);
        assert_eq!(launches.len(), 1, "{system:?}");
        let nothing = OnDisk {
            file: false,
            folder: false,
        };
        assert!(plan(system, &written, nothing).is_empty(), "{system:?}");
    }
}

/// A name starting with `-`, or holding spaces and commas, stays one
/// argument: the whole absolute path, never an option.
#[test]
fn an_odd_name_stays_one_argument() {
    let path = "/Users/b/Downloads/-rf, x y.txt";
    let launches = plan(
        DesktopSystem::MacOs,
        &written(DesktopSystem::MacOs, path),
        BOTH,
    );
    assert_eq!(launches[0].args, [plain("-R"), plain(path)]);
    let path = r"C:\dl\-rf, x y.txt";
    let launches = plan(
        DesktopSystem::Windows,
        &written(DesktopSystem::Windows, path),
        BOTH,
    );
    assert_eq!(
        launches[0].args,
        [Arg::Verbatim(format!("/select,\"{path}\""))]
    );
}

/// No plan ever hands the file to a command that could open it: on macOS
/// always after `-R`, on Windows always after `/select,`, elsewhere never.
#[test]
fn no_plan_opens_the_file() {
    for (system, path) in [
        (DesktopSystem::MacOs, "/Users/b/Downloads/run.command"),
        (DesktopSystem::Windows, r"C:\dl\setup.exe"),
        (DesktopSystem::Other, "/home/b/run.sh"),
    ] {
        for launch in plan(system, &written(system, path), BOTH) {
            let file_alone = launch.args.iter().any(|arg| match arg {
                Arg::Plain(text) => text == path,
                Arg::Verbatim(text) => text == &format!("\"{path}\""),
            });
            let revealed = launch.args.first() == Some(&plain("-R"));
            assert!(!file_alone || revealed, "{system:?}: {launch:?}");
        }
    }
}

/// A relative path (which could start with `-`), a root or a quote are
/// refused: nothing to run.
#[test]
fn only_an_absolute_file_path_is_planned() {
    for (system, path) in [
        (DesktopSystem::MacOs, "-rf"),
        (DesktopSystem::MacOs, "Downloads/a.txt"),
        (DesktopSystem::MacOs, "/"),
        (DesktopSystem::Windows, r"dl\a.txt"),
        (DesktopSystem::Windows, r"C:a.txt"),
        (DesktopSystem::Windows, r"C:\"),
    ] {
        assert!(
            Written::of(system, Path::new(path)).is_none(),
            "{system:?} {path}"
        );
    }
    let at_root = written(DesktopSystem::Windows, r"C:\a.txt");
    assert_eq!(at_root.folder(), Path::new(r"C:\"));
    let at_root = written(DesktopSystem::MacOs, "/a.txt");
    assert_eq!(at_root.folder(), Path::new("/"));
    let unc = written(DesktopSystem::Windows, r"\\nas\share\a.txt");
    assert_eq!(unc.folder(), Path::new(r"\\nas\share"));
    let quote = Written {
        file: r#"C:\dl\a".txt"#.to_owned(),
        folder: r"C:\dl".to_owned(),
    };
    assert_eq!(plan(DesktopSystem::Windows, &quote, BOTH).len(), 1);
}
