//! The client decides what I may do in one file, `state/rights.rs`. This
//! test reads the code that holds the state of a server and all that is drawn
//! from it, outside tests, and refuses a role or a channel policy read anywhere
//! else, but for the lines of [`SHOWN`], which only show or carry one.
//!
//! What counts as a read is in [`reads`]. `DirectPolicy` is not a right: it is
//! my own choice to refuse direct messages.

#[allow(dead_code, reason = "only its reading of the sources is used here")]
mod f156;

use std::path::{Path, PathBuf};

use f156::source;

/// The only file that decides.
const RIGHTS: &str = "client-core/src/state/rights.rs";

/// What is read, relative to `crates`. The rest of `client-core` has no state:
/// it carries the messages of the server, or holds their texts.
const READ: [&str; 5] = [
    "client-core/src/app",
    "client-core/src/state",
    "client-core/src/admin_tools",
    "client-core/src/servers",
    "client/src",
];

/// Servers made up to measure the client, relative to `crates`.
const EXCLUDED: &str = "client-core/src/app/runtime/measure";

/// Lines allowed to read a role or a policy, by file, and why. One more line,
/// even in these files, makes the test fail.
const SHOWN: [(&str, &str, &[&str]); 13] = [
    (
        "client-core/src/state/role.rs",
        "says whether someone is an admin, to show it, until T272",
        &[
            "if standing.has(Protection::Admin) {",
            "Access::Admin { .. } => Self::Admin,",
            "Access::Member { .. } => Self::Member,",
            "let role_id = known.find(|role| role.kind == RoleKind::Admin)?.id;",
            "Role::mine(&self.roles)",
        ],
    ),
    (
        "client-core/src/app/model/events.rs",
        "remembers my role, to say when it changes",
        &["self.alerts.roles.insert(server, state.role());"],
    ),
    (
        "client-core/src/app/model/event_alerts.rs",
        "remembers my role, to say when it changes",
        &["self.alerts.roles.insert(server, state.role());"],
    ),
    (
        "client-core/src/app/model/alerts.rs",
        "says that my role changed",
        &[
            "role_changed(Role::mine(roles), known)",
            "Role::Admin if known.redeeming => Alert::default(),",
            "Role::Admin => Alert::target(CueKind::Promoted, AlertText::Promoted(server)),",
            "Role::Member => Alert::target(CueKind::Demoted, AlertText::Demoted(server)),",
        ],
    ),
    (
        "client-core/src/app/model/member_card/rights.rs",
        "names the role that the button gives, the one they do not have",
        &[
            ".map(|profile| Role::of(&profile.standing))",
            "online.map(|online| Role::of(&online.standing))",
            "Role::Admin => Role::Member,",
            "Role::Member => Role::Admin,",
        ],
    ),
    (
        "client-core/src/app/view/member_card/mod.rs",
        "label of the role on the card",
        &["MemberCardLabel::Role(Role::of(&profile.standing))"],
    ),
    (
        "client-core/src/app/view/server.rs",
        "label of my role",
        &["role: ServersLabel::Role(state.role()).text(lang).to_owned(),"],
    ),
    (
        "client-core/src/app/view/admin/members.rs",
        "label and choice of the role of each member",
        &[
            "role: Role::of(&user.standing),",
            "role: Role::of(&member.standing),",
            "let role = MemberCardLabel::Role(known.role).text(self.lang);",
            "role: self.role(&known),",
            "&known.role,",
            "[Role::Member, Role::Admin],",
        ],
    ),
    (
        "client-core/src/app/view/admin/channel_settings.rs",
        "choices of the settings of a channel",
        &[
            "SharePolicy::Everyone,",
            "SharePolicy::Admins,",
            "SharePolicy::Nobody,",
            "[ChannelAudience::Everyone, ChannelAudience::Admins],",
            "[FilePolicy::Everyone, FilePolicy::Admins, FilePolicy::Nobody],",
        ],
    ),
    (
        "client-core/src/app/view/playback_admin.rs",
        "choices of the settings of a channel",
        &[
            "PlaybackPolicy::Everyone,",
            "PlaybackPolicy::Admins,",
            "PlaybackPolicy::Nobody,",
        ],
    ),
    (
        "client-core/src/admin_tools/users.rs",
        "label of the role in the list of users",
        &[
            "let role = match Role::of(&profile.standing) {",
            "Role::Admin => \"admin\",",
            "Role::Member => \"membre\",",
        ],
    ),
    (
        "client/src/views/user_panel.rs",
        "draws the label of my role",
        &[".child(caption(server.role.clone(), t).truncate())"],
    ),
    (
        "client/src/views/admin_members.rs",
        "draws the choice of a role",
        &["select_in_row(&view.role, ctx)"],
    ),
];

/// Types whose variants say who may do something.
const TYPES: [&str; 8] = [
    "Role",
    "RoleKind",
    "Access",
    "Protection",
    "ChannelAudience",
    "FilePolicy",
    "SharePolicy",
    "PlaybackPolicy",
];

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Words of the code, with their place.
fn words(code: &str) -> impl Iterator<Item = (usize, &str)> {
    code.split(|c| !is_word(c))
        .filter(|word| !word.is_empty())
        .map(|word| (word.as_ptr() as usize - code.as_ptr() as usize, word))
}

/// Places of `code` where a role or a policy is read:
/// - a variant (`Role::Admin`), or another name given to its type: deciding
///   from a policy cannot do without one;
/// - the role of someone (`.role`, `.role()`), but not where it is written.
fn reads(code: &str) -> Vec<usize> {
    words(code)
        .filter(|(at, word)| {
            let before = code[..*at].trim_end();
            let after = code[at + word.len()..].trim_start();
            let written = after.starts_with('=') && !after.starts_with("==");
            let variant = after.starts_with("::") || after.starts_with("as ");
            (TYPES.contains(word) && variant)
                || (*word == "role" && before.ends_with('.') && !written)
        })
        .map(|(at, _)| at)
        .collect()
}

/// Lines of `source` that read a role or a policy, each once.
fn lines(source: &str) -> Vec<(usize, String)> {
    let code = source::code(source);
    let mut lines: Vec<usize> = reads(&code)
        .into_iter()
        .map(|at| code[..at].matches('\n').count())
        .collect();
    lines.sort_unstable();
    lines.dedup();
    let text = |line: usize| source.lines().nth(line).unwrap_or_default().trim();
    lines
        .into_iter()
        .map(|line| (line + 1, text(line).to_owned()))
        .collect()
}

/// Files of tests: their names, or a module that only tests declare.
fn is_test(path: &Path) -> bool {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    name == "tests" || name.ends_with("_tests") || name == "fake" || name == "fixtures"
}

fn rust_files(crates: &Path, dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let shown = path.strip_prefix(crates).unwrap().with_extension("");
        if is_test(&path) || shown == Path::new(EXCLUDED) {
            continue;
        }
        if path.is_dir() {
            rust_files(crates, &path, files);
        } else if path.extension().is_some_and(|kind| kind == "rs") {
            files.push(path);
        }
    }
}

#[test]
fn roles_and_policies_are_read_in_one_place() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for source in READ {
        rust_files(crates, &crates.join(source), &mut files);
    }
    // A wrong path must not make the test pass without reading anything.
    assert!(files.len() > 300, "only {} files read", files.len());
    let mut left: Vec<(&str, &str)> = SHOWN
        .iter()
        .flat_map(|(path, _, lines)| lines.iter().map(|line| (*path, *line)))
        .collect();
    let mut refused = Vec::new();
    let mut decides = 0;
    for file in files {
        let shown = file.strip_prefix(crates).unwrap().to_string_lossy();
        let shown = shown.replace('\\', "/");
        let found = lines(&std::fs::read_to_string(&file).unwrap());
        if shown == RIGHTS {
            decides = found.len();
            continue;
        }
        for (line, text) in found {
            let known = left
                .iter()
                .position(|(path, allowed)| *path == shown && *allowed == text);
            match known {
                Some(index) => {
                    left.remove(index);
                }
                None => refused.push(format!("{shown}:{line}: {text}")),
            }
        }
    }
    assert!(decides > 10, "{RIGHTS} reads the roles and the policies");
    assert!(
        refused.is_empty(),
        "role or policy read outside {RIGHTS}; ask `may`, `may_in` or `may_on`, or add the line \
         to SHOWN if it only shows it:\n{}",
        refused.join("\n")
    );
    assert!(left.is_empty(), "lines of SHOWN that are gone: {left:#?}");
}

#[test]
fn each_way_to_read_a_right_is_found() {
    for source in [
        "if state.role() == Role::Admin {}",
        "matches!(roles.access, Access::Admin { .. })",
        "if standing.has(Protection::Admin) {}",
        "role.kind == RoleKind::Admin",
        "if state.role() != other {}",
        "match user.role { _ => {} }",
        "let same = user\n    .role\n    .eq(&mine);",
        "let admin = disvoice_client_core::Role::Admin;",
        "use disvoice_client_core::Role as Rank;",
        "use disvoice_client_core::Role::*;",
        "matches!(policy, FilePolicy::Everyone)",
        "matches!(policy, SharePolicy::Nobody)",
        "matches!(policy, PlaybackPolicy::Admins)",
        "matches!(access, ChannelAudience::Admins)",
        "let open = info.files == FilePolicy::default();",
    ] {
        assert!(!lines(source).is_empty(), "{source}");
    }
}

#[test]
fn what_is_not_a_right_is_not_found() {
    for source in [
        "use disvoice_protocol::{Access, SharePolicy};",
        "SetRole(UserId, Role),",
        "ServersLabel::Role(name)",
        "// Role::Admin",
        "let text = \"Role::Admin\";",
        "let mid = lines.mid(TrackRole::Share);",
        "user.role = role;",
        "files: channel.files,",
        "#[cfg(test)]\nmod tests {\n    const ME: Role = Role::Admin;\n}",
    ] {
        assert_eq!(lines(source), [], "{source}");
    }
}
