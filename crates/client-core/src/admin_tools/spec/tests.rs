//! Names, schemas and descriptions of the tools.

use super::*;

#[test]
fn names_round_trip_and_are_unique() {
    for tool in ToolName::ALL {
        assert_eq!(ToolName::from_name(tool.as_str()), Some(tool));
    }
    assert_eq!(ToolName::from_name("drop_database"), None);
}

/// Each schema is a closed object, and its fields are the ones read.
#[test]
fn schemas_describe_the_arguments() {
    let specs = tool_specs();
    assert_eq!(specs.len(), ToolName::ALL.len());
    for spec in &specs {
        assert_eq!(spec.input_schema["type"], "object", "{:?}", spec.name);
        assert_eq!(spec.input_schema["additionalProperties"], false);
        assert!(!spec.input_schema.contains_key("$schema"));
        assert!(!spec.description.is_empty());
    }
    let apply = ToolName::ApplyConfig.spec().input_schema;
    let required = apply["required"].as_array().unwrap();
    assert_eq!(required.len(), 2, "allow_deletions is optional");
    assert!(apply["properties"]["allow_deletions"]["description"].is_string());
    let ban = ToolName::Ban.spec().input_schema;
    assert_eq!(ban["required"], serde_json::json!(["user_id"]));
    let cleanup = ToolName::ApplyCleanup.spec().input_schema;
    assert_eq!(cleanup["required"], serde_json::json!(["kind"]));
    let kinds: Vec<&Value> = cleanup["properties"]["kind"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .map(|kind| &kind["const"])
        .collect();
    assert_eq!(
        kinds,
        [
            "channel_messages",
            "channel_files",
            "files_older_than",
            "file",
            "direct_messages_older_than"
        ]
    );
    assert!(
        !serde_json::to_string(&cleanup).unwrap().contains("$ref"),
        "the kind is inlined: {cleanup:?}"
    );
}

/// `days` is bounded in the schema; identifiers stay plain integers.
#[test]
fn cleanup_schemas_bound_the_days() {
    for tool in [ToolName::PlanCleanup, ToolName::ApplyCleanup] {
        let days = &tool.spec().input_schema["properties"]["days"];
        assert_eq!(days["minimum"], 1, "{tool:?}: {days}");
        assert_eq!(days["maximum"], 3650, "{tool:?}: {days}");
        let schema = tool.spec().input_schema;
        for id in ["channel_id", "file_id"] {
            let field = &schema["properties"][id];
            assert_eq!(
                field["type"],
                serde_json::json!(["integer", "null"]),
                "{field}"
            );
        }
    }
    let kick = ToolName::Kick.spec().input_schema;
    assert_eq!(kick["properties"]["user_id"]["type"], "integer");
}

/// F262: the configuration tools name the settings of V1.6, and say
/// that the content of the GIF library is not theirs.
#[test]
fn configuration_tools_name_the_storage_settings() {
    let read = ToolName::ReadConfig.spec().description;
    for key in [
        "files",
        "keep_files",
        "keep_messages",
        "[storage]",
        "max_file_mb",
        "total_quota_mb",
        "member_quota_mb",
        "gif_library",
    ] {
        assert!(read.contains(key), "{key}");
    }
    assert!(read.contains("Le contenu de la banque de GIF ne se gère pas"));
    assert!(
        ToolName::ApplyConfig
            .spec()
            .description
            .contains("rétention")
    );
}

/// F604, F611: the configuration tools name the lists and the settings of
/// `[defaults]`, what a category or a channel has of its own, and who is in an
/// empty list.
#[test]
fn configuration_tools_describe_the_settings_of_the_channels() {
    let read = ToolName::ReadConfig.spec().description;
    for key in [
        "[defaults]",
        "view (voir et rejoindre)",
        "write (écrire)",
        "react (réagir)",
        "send_files (envoyer des fichiers",
        "mention_everyone (@tous)",
        "speak (parler)",
        "liste de noms de rôles",
        "[\"Tout le monde\"] ouvre à tous",
        "[] réserve aux admins",
        "history (\"since_join\" ou \"full\")",
        "formatting (\"enabled\" ou \"disabled\")",
        "bitrate_kbps",
    ] {
        assert!(read.contains(key), "{key}");
    }
}

/// F371: the configuration tools name `[direct_messages]` and
/// `server_photo`, and say that no conversation is in the TOML; the
/// storage tools name the purge of the direct messages.
#[test]
fn tools_describe_the_direct_messages_without_reading_them() {
    for tool in [ToolName::ReadConfig, ToolName::PlanConfig] {
        let description = tool.spec().description;
        for key in ["[direct_messages]", "server_photo"] {
            assert!(description.contains(key), "{tool:?}: {key}");
        }
    }
    let read = ToolName::ReadConfig.spec().description;
    for key in ["enabled", "groups", "keep"] {
        assert!(read.contains(key), "{key}");
    }
    assert!(read.contains("Aucune conversation n'apparaît dans ce TOML"));
    assert!(read.contains("aucun outil n'ouvre, ne liste ni ne lit une conversation"));
    let storage = ToolName::ReadStorage.spec().description;
    assert!(storage.contains("messages privés"), "{storage}");
    assert!(storage.contains("photo du serveur"), "{storage}");
    assert!(storage.contains("thème du serveur"), "{storage}");
    for tool in [ToolName::PlanCleanup, ToolName::ApplyCleanup] {
        let days = &tool.spec().input_schema["properties"]["days"]["description"];
        assert!(
            days.as_str()
                .unwrap()
                .contains("direct_messages_older_than"),
            "{tool:?}: {days}"
        );
    }
    assert!(
        ToolName::PlanCleanup
            .spec()
            .description
            .contains("direct_messages_older_than")
    );
}

/// F313: the MCP and the bot share this list, and V1.7 adds no tool
/// to it. `[profile]` goes through the configuration tools, and no
/// tool changes the profile of a member.
#[test]
fn no_tool_writes_a_profile() {
    let names: Vec<&str> = ToolName::ALL.iter().map(|tool| tool.as_str()).collect();
    assert_eq!(
        names,
        [
            "read_config",
            "plan_config",
            "apply_config",
            "list_users",
            "kick",
            "ban",
            "unban",
            "read_storage",
            "plan_cleanup",
            "apply_cleanup",
        ]
    );
    let read = ToolName::ReadConfig.spec().description;
    for key in ["[profile]", "photos", "links", "taglines"] {
        assert!(read.contains(key), "{key}");
    }
    assert!(read.contains("Aucun outil ne modifie le profil d'un membre."));
}

/// F400, F401: the configuration tools describe `[link_previews]`, its
/// three keys, the rules of the domains and the sentence of F400; turning
/// the previews off or changing a list is a modification; the storage
/// tool names the weight of the previews, and no tool gives their content.
#[test]
fn tools_describe_the_link_previews_without_their_content() {
    let read = ToolName::ReadConfig.spec().description;
    for key in [
        "[link_previews]",
        "enabled",
        "allowed_domains",
        "blocked_domains",
        "100 domaines au plus",
        "xn--",
        "localhost",
    ] {
        assert!(read.contains(key), "{key}");
    }
    let f400 = "Quand les aperçus sont activés, le serveur contacte les sites cités dans les \
        messages, messages privés compris. Ces sites voient l'adresse du serveur, jamais \
        celle des membres. Le serveur, ou le programme de musique qui lui est relié, contacte \
        aussi YouTube quand une musique ou une vidéo est cherchée ou lancée, même si les aperçus sont désactivés ou YouTube bloqué pour eux.";
    assert!(read.contains(f400), "{read}");
    assert!(read.contains("Aucun outil ne donne le titre, la description, l'image ni le lien"));
    let plan = ToolName::PlanConfig.spec().description;
    assert!(plan.contains("[link_previews]"), "{plan}");
    assert!(plan.contains("jamais une suppression"), "{plan}");
    let storage = ToolName::ReadStorage.spec().description;
    assert!(storage.contains("aperçus de liens"), "{storage}");
    assert!(storage.contains("aucun aperçu n'est montré"), "{storage}");
}

/// F438: the configuration tools describe the attenuation of the
/// priority speaker, its bounds, its default and what it does.
#[test]
fn configuration_tools_describe_the_priority_attenuation() {
    let read = ToolName::ReadConfig.spec().description;
    for key in [
        "priority_attenuation_percent",
        "à la racine",
        "facultatif",
        "de 0 à 100",
        "par pas de 10",
        "70 par défaut",
        "appliqué à chaud",
        "le son des partages",
        "30 % de leur niveau",
        "0 n'a aucun effet",
        "100 les coupe",
    ] {
        assert!(read.contains(key), "{key}");
    }
}

/// F475: the configuration tools describe the limits of the videos and the
/// right to send a webcam, with their values and their defaults.
#[test]
fn configuration_tools_describe_the_videos() {
    let read = ToolName::ReadConfig.spec().description;
    for key in [
        "share (partager son écran)",
        "webcam (allumer sa webcam)",
        "Retirer un rôle de share ou de webcam arrête aussitôt les partages",
        "share_max_definition (\"720p\", \"1080p\" ou \"1440p\", par défaut \"1440p\")",
        "share_max_frame_rate (30 ou 60, par défaut 60)",
        "share_max_bitrate_kbps (de 1000 à 20000, par défaut 8000)",
        "webcams_per_channel (de 1 à 16, par défaut 8)",
        "webcam_max_definition (\"480p\", \"720p\" ou \"1080p\", par défaut \"1080p\")",
        "webcam_max_bitrate_kbps (de 500 à 6000, par défaut 3000)",
    ] {
        assert!(read.contains(key), "{key}");
    }
}

/// F541, F542, F545: the configuration tools describe the right to launch
/// music and videos, their switch and the key of the music program, which is
/// asked for, never made up; none of the changes is a deletion.
#[test]
fn configuration_tools_describe_the_music_and_videos() {
    let read = ToolName::ReadConfig.spec().description;
    for key in [
        "launch (lancer musique et vidéos)",
        "control (contrôler celles des autres)",
        "personne n'en lance, admins compris",
        "[playback]",
        "companion_key (facultatif : clé publique Ed25519",
        "64 caractères hexadécimaux",
        "Ne jamais inventer cette clé",
        "Retirer un rôle de launch, ou désactiver, arrête aussitôt ce qui n'est \
         plus permis, lecture en cours et file comprises.",
        "Aucun outil ne lance, n'arrête ni ne liste une musique ou une vidéo.",
    ] {
        assert!(read.contains(key), "{key}");
    }
    let plan = ToolName::PlanConfig.spec().description;
    for key in ["[playback] (enabled)", "companion_key"] {
        assert!(plan.contains(key), "{key}");
    }
}
