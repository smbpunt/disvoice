//! Options that the configuration file of an older server does not have: added at
//! startup as the server has them (F627), and not mistaken for those that the
//! admin took out (F628). When things go wrong: `new_options_limits.rs`.

mod common;
mod mirror_common;
mod support;

use common::Client;
use disvoice_protocol::{ConfigRevision, ConfigText};
use disvoice_server::RunningServer;
use mirror_common::options::{
    added_lines, annotated, left_by_an_older_server, option, options_of, synced, told, without,
    written,
};
use mirror_common::{
    Paths, channel_block, has_channel, log_until, logs, start_mirrored, try_start,
};

/// Configuration of the server, as a client reads it.
async fn config(admin: &Client, server: &RunningServer) -> (ConfigText, ConfigRevision) {
    let session = admin.connect(server.local_addr(), "chef", None).await;
    let config = session.unwrap().get_config().await.unwrap();
    (config.toml, config.revision)
}

/// Starts and stops the server; its configuration meanwhile.
async fn run(admin: &Client, paths: &Paths) -> (ConfigText, ConfigRevision) {
    let server = start_mirrored(paths).await;
    let config = config(admin, &server).await;
    server.shutdown().await;
    config
}

/// F627, required: each option, taken out of both files of a server that has
/// none at its starting value, comes back with its comment and the value of the
/// database, which does not change; the rest is the same to the byte.
#[tokio::test]
async fn each_new_option_comes_with_the_value_of_the_server() {
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let (full, before) = (paths.read(), run(&admin, &paths).await);
    let options = options_of(&full);
    assert!(options.len() > 30, "{options:?}");
    for name in options.keys() {
        // Nobody knows them but the file.
        if name.0.as_deref() == Some("network") {
            continue;
        }
        let older = without(&full, name);
        left_by_an_older_server(&paths, &older);
        assert_eq!(run(&admin, &paths).await, before, "{name:?}");
        let completed = paths.read();
        assert_eq!(options_of(&completed), options, "{name:?}");
        let added = added_lines(&older, &completed);
        let (last, comment) = added.split_last().unwrap();
        assert!(last.starts_with(&name.1), "{name:?}: {added:?}");
        let commented = !comment.is_empty() && comment.iter().all(|line| line.starts_with('#'));
        assert!(commented, "{name:?}: {added:?}");
        assert_eq!(std::fs::read_to_string(synced(&paths)).unwrap(), completed);
    }
}

/// F627: the values already there are not written again: a list over several
/// lines keeps its shape and the comments inside it, where options are added as
/// elsewhere.
#[tokio::test]
async fn comments_inside_the_lists_stay() {
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let text = paths
        .read()
        .replace(
            "rights = [\"see_members\"]",
            "rights = [   # peu de chose\n    # Se parler.\n    \"see_members\",  # et se voir\n]",
        )
        .replace(
            "webcam = [\"Habitués\"]",
            "webcam = [\n\t# Pas les autres.\n\t\"Habitués\" , # la fibre\n]",
        )
        .replace(
            "allowed_domains = [\"exemple.org\", ",
            "allowed_domains = [\n  \"exemple.org\", # à nous\n  ",
        );
    for inside in ["# Se parler.", "# Pas les autres.", "# à nous"] {
        assert!(text.contains(inside), "{inside}");
    }
    paths.write(&text);
    let state = run(&admin, &paths).await;
    assert_eq!(paths.read(), text);
    let new = [
        "defaults.launch",
        "link_previews.blocked_domains",
        "max_users",
    ];
    let older = new
        .iter()
        .fold(text, |text, name| without(&text, &option(name)));
    left_by_an_older_server(&paths, &older);
    assert_eq!(run(&admin, &paths).await, state);
    let added = added_lines(&older, &paths.read()).join("");
    for line in [
        "launch = [\"Tous\"]\n",
        "blocked_domains = [\"pub",
        "max_users = 12\n",
    ] {
        assert!(added.contains(line), "{line}: {added}");
    }
}

/// F627: an address or a port that neither file has is not made up: it could
/// open the server to a network that its admin had closed.
#[tokio::test]
async fn a_missing_address_is_still_required() {
    let paths = annotated(&Client::new()).await;
    for key in ["bind_address", "websocket_port", "audio_port"] {
        let older = without(&paths.read(), &option(&format!("network.{key}")));
        let full = paths.read();
        left_by_an_older_server(&paths, &older);
        let error = try_start(&paths, None).await.err().unwrap().to_string();
        assert!(error.contains(&format!("« {key} » manquant")), "{error}");
        assert_eq!(paths.read(), older);
        left_by_an_older_server(&paths, &full);
    }
}

/// F627: every option missing at once, those of `[defaults]` included. The logs
/// name them once, and the second startup writes nothing.
#[tokio::test]
async fn a_second_startup_writes_nothing() {
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let (full, before) = (paths.read(), run(&admin, &paths).await);
    let options = options_of(&full);
    let mut older = full;
    let new = options.keys().filter(|(section, key)| {
        // `name` and `admins` say who the server is.
        section.as_deref() != Some("network") && !["name", "admins"].contains(&key.as_str())
    });
    let new: Vec<_> = new.cloned().collect();
    for name in &new {
        older = without(&older, name);
    }
    left_by_an_older_server(&paths, &older);
    assert_eq!(run(&admin, &paths).await, before);
    assert_eq!(options_of(&paths.read()), options);
    added_lines(&older, &paths.read());
    let said = told(&paths);
    let [said] = said.as_slice() else {
        panic!("said once: {said:?}");
    };
    for (section, key) in &new {
        let name = section
            .as_ref()
            .map_or(key.clone(), |s| format!("{s}.{key}"));
        assert!(said.split(", ").any(|said| said == name), "{name}: {said}");
    }

    let after = written(&paths);
    for _ in 0..2 {
        assert_eq!(run(&admin, &paths).await, before);
        assert!(written(&paths) == after, "written again");
    }
    assert_eq!(told(&paths).len(), 1);
}

/// F628: a line that the admin takes out, while the server is stopped or runs,
/// means what it always did, the starting value, and is not put back: neither
/// now nor at a later startup, even one that adds another option.
#[tokio::test]
async fn an_option_taken_out_by_the_admin_is_not_put_back() {
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let photos = option("profile.photos");
    let text = without(&paths.read(), &photos);
    paths.write(&text);
    for _ in 0..3 {
        let (state, _) = run(&admin, &paths).await;
        assert_eq!(options_of(state.as_str())[&photos], "true");
        assert_eq!(paths.read(), text);
    }

    let server = start_mirrored(&paths).await;
    let links = option("profile.links");
    let text = without(&text, &links);
    paths.write(&text);
    let applied = format!("configuration applied from {}", paths.file.display());
    let count = || logs().matches(&applied).count();
    let before = count();
    while count() == before {
        tokio::time::sleep(mirror_common::POLL).await;
    }
    let (state, _) = config(&admin, &server).await;
    assert_eq!(options_of(state.as_str())[&links], "true");
    server.shutdown().await;
    run(&admin, &paths).await;
    assert_eq!(paths.read(), text);
    assert!(told(&paths).is_empty(), "{:?}", told(&paths));

    // A newer server: its option arrives, the two others do not.
    let record = std::fs::read_to_string(synced(&paths)).unwrap();
    let launch = option("defaults.launch");
    paths.write(&without(&text, &launch));
    std::fs::write(synced(&paths), without(&record, &launch)).unwrap();
    run(&admin, &paths).await;
    assert_eq!(told(&paths), ["defaults.launch"]);
    assert_eq!(options_of(&paths.read()), options_of(&text));
}

/// F628: a line of `[defaults]` that only the file lacks is still required, even
/// when another one is new: the file is refused where its admin reads it, and
/// left as it is.
#[tokio::test]
async fn a_line_of_the_defaults_taken_out_is_still_refused() {
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let (full, before) = (paths.read(), run(&admin, &paths).await);
    let (view, photo) = (option("defaults.view"), option("server_photo"));
    for new in [None, Some(photo)] {
        let older = new.map_or(full.clone(), |new| without(&full, &new));
        left_by_an_older_server(&paths, &older);
        let text = without(&older, &view);
        paths.write(&text);
        assert_eq!(run(&admin, &paths).await, before);
        assert_eq!(paths.read(), text);
        let header = text.lines().position(|line| line == "[defaults]").unwrap();
        let said = format!("ligne {} : champ obligatoire « view » manquant", header + 1);
        let file = format!("{} invalid", paths.file.display());
        log_until(|line| line.contains(&file) && line.contains(&said)).await;
    }
    assert!(told(&paths).is_empty());
}

/// F627: what the admin changes during the very shutdown of the update is
/// applied, a value given to the new option included, and what the file does not
/// say of the others comes from the database.
#[tokio::test]
async fn a_file_edited_during_the_update_is_applied_and_completed() {
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let (launch, keep) = (option("defaults.launch"), option("direct_messages.keep"));
    let (react, full) = (option("defaults.react"), paths.read());
    let older = [&launch, &keep, &react]
        .into_iter()
        .fold(full.clone(), |text, name| without(&text, name));
    left_by_an_older_server(&paths, &older);
    let edited = older
        .replace("max_users = 12", "max_users = 34   # plus de monde")
        .replace("name = \"Habitués\" ", "name = \"Fidèles\" ")
        .replace("\"Habitués\"", "\"Fidèles\"")
        .replace("[direct_messages]\n", "[direct_messages]\nkeep = 7\n")
        + &channel_block(None, "neuf", "text");
    paths.write(&edited);

    let (state, _) = run(&admin, &paths).await;
    let (state, file) = (options_of(state.as_str()), options_of(&paths.read()));
    assert_eq!(state, file);
    let value = |name: &str| file[&option(name)].as_str();
    assert_eq!(
        (value("max_users"), value("direct_messages.keep")),
        ("34", "7")
    );
    assert_eq!(
        (value("defaults.launch"), value("defaults.react")),
        ("[\"Tous\"]", "[\"Tous\"]")
    );
    assert_eq!(value("defaults.write"), "[\"Fidèles\"]");
    assert!(has_channel(&paths.read(), 3), "{}", paths.read());
    assert_eq!(told(&paths), ["defaults.react, defaults.launch"]);
    // The blocks, one of which is new, have their own tests.
    let head = |text: &str| text[..text.find("[[channels]]").unwrap()].to_owned();
    added_lines(&head(&edited), &head(&paths.read()));
}

/// F627: once the file is completed, a client reads, plans and applies as
/// before, and what it changes goes to the line added.
#[tokio::test]
async fn a_client_plans_and_applies_after_the_addition() {
    use disvoice_protocol::DeletionPolicy;
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let launch = option("defaults.launch");
    let older = without(&without(&paths.read(), &launch), &option("server_photo"));
    left_by_an_older_server(&paths, &older);
    let server = start_mirrored(&paths).await;
    let session = admin.connect(server.local_addr(), "chef", None).await;
    let mut chief = session.unwrap();

    let config = chief.get_config().await.unwrap();
    for text in [config.toml.clone(), ConfigText::new(paths.read()).unwrap()] {
        let plan = chief.plan_config(text, config.revision).await.unwrap();
        assert!(plan.changes.is_empty(), "{:?}", plan.changes);
    }
    let wanted = paths.read().replace("launch = [\"Tous\"]", "launch = []");
    let wanted = ConfigText::new(wanted).unwrap();
    let plan = chief.plan_config(wanted.clone(), config.revision).await;
    assert_eq!(plan.unwrap().changes.len(), 1);
    let refuse = DeletionPolicy::Refuse;
    let applied = chief.apply_config(wanted, config.revision, refuse).await;
    assert_eq!(applied.unwrap().changes.len(), 1);
    let file = paths
        .file_until(|text| text.contains("\nlaunch = []"))
        .await;
    assert_eq!(file.matches("\nlaunch = ").count(), 1, "{file}");
    drop(chief);
    server.shutdown().await;
}
