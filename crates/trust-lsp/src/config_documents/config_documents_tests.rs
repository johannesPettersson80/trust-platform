//! The configuration documents that the server keeps apart from the sources, and their hover
//! (specification 14 §6.6.12; specification 25 §12.2).

use rustc_hash::FxHashSet;
use serde_json::{json, Value};
use tower_lsp::lsp_types::{
    DidChangeTextDocumentParams, HoverContents, Position, Range, TextDocumentContentChangeEvent,
    TextDocumentItem, Url, VersionedTextDocumentIdentifier,
};

use super::{is_config_document, is_settings_file, registrations, ConfigDocuments};

const REFERENCE: &str = "[runtime.toml reference](https://johannespettersson80.github.io/\
                         trust-platform/reference/config/runtime-toml/)";

const IO_REFERENCE: &str = "[io.toml reference](https://johannespettersson80.github.io/\
                            trust-platform/reference/config/io-toml/)";

const SIMULATION_REFERENCE: &str = "[simulation.toml reference](https://johannespettersson80.\
                                    github.io/trust-platform/reference/config/simulation-toml/)";

const ADS_REFERENCE: &str = "[ads.toml reference](https://johannespettersson80.github.io/\
                             trust-platform/reference/config/ads-toml/)";

const OPCUA_CLIENT_REFERENCE: &str = "[opcua_client.toml reference](https://\
                                      johannespettersson80.github.io/trust-platform/reference/\
                                      config/opcua-client-toml/)";

const TRUST_LSP_REFERENCE: &str = "[trust-lsp.toml reference](https://johannespettersson80.github.\
                                   io/trust-platform/reference/config/trust-lsp-toml/)";

const FLEET_REFERENCE: &str = "[fleet.toml reference](https://johannespettersson80.github.io/\
                               trust-platform/reference/config/fleet-toml/)";

const TRUST_REFERENCE: &str = "[trust.toml reference](https://johannespettersson80.github.io/\
                               trust-platform/reference/config/trust-toml/)";

/// Line 4 holds `variable` after `"Värme hög"`, whose `ä` and `ö` take two bytes each in UTF-8
/// and one UTF-16 unit each: `variable` starts at UTF-16 column 32 and byte 34 of its line.
const DOCUMENT: &str = "[runtime.mesh]\n\
                        connect = [\"tcp/10.0.0.2:5200\"]\n\
                        \n\
                        [runtime.observability]\n\
                        alerts = [{ name = \"Värme hög\", variable = \"P1.Temp\", \
                        above = 80.0 }]\n";

fn uri(path: &str) -> Url {
    Url::parse(&format!("file:///plant{path}")).expect("a file URI")
}

fn opened(documents: &ConfigDocuments, path: &str, text: &str) -> bool {
    documents.open(&TextDocumentItem {
        uri: uri(path),
        language_id: "toml".into(),
        version: 1,
        text: text.into(),
    })
}

/// The hover at `line`, `character` of the document at `path`: its first line, whether it ends
/// with the reference link, and its range.
fn hover_at(
    documents: &ConfigDocuments,
    path: &str,
    line: u32,
    character: u32,
) -> Option<(String, bool, Range)> {
    let hover = documents.hover(&uri(path), Position::new(line, character))?;
    let HoverContents::Markup(markup) = hover.contents else {
        panic!("a Markdown hover");
    };
    let first = markup.value.lines().next().unwrap_or_default().to_owned();
    Some((first, markup.value.ends_with(REFERENCE), hover.range?))
}

fn range(line: u32, start: u32, end: u32) -> Range {
    Range::new(Position::new(line, start), Position::new(line, end))
}

/// A document is a configuration document by its file name, `runtime.toml`, `io.toml`,
/// `simulation.toml`, `ads.toml`, `opcua_client.toml`, `fleet.toml`, `trust.toml` or the project's
/// settings file by any of its three names, `trust-lsp.toml`, `.trust-lsp.toml` and
/// `trustlsp.toml`, in any folder; a source, a copy with another name and a file inside a folder of
/// that name are not. Only the settings file is the settings file. Wrong behaviour caught: a
/// Structured Text source taken from the analysis, `io.toml` or `.trust-lsp.toml` read as
/// Structured Text, `runtime.toml.bak` described as if the runtime read it, or `runtime.toml`,
/// `fleet.toml` or `trust.toml` given the settings file's links and warnings.
#[test]
fn a_configuration_document_is_told_by_its_file_name() {
    for name in ["trust-lsp.toml", ".trust-lsp.toml", "trustlsp.toml"] {
        assert!(
            is_config_document(&uri(&format!("/line%202/{name}"))),
            "{name}"
        );
        assert!(
            is_settings_file(&uri(&format!("/line%202/{name}"))),
            "{name}"
        );
    }
    for name in ["trust-lsp.toml.bak", "my-trust-lsp.toml", "trust-lsp.lock"] {
        assert!(!is_config_document(&uri(&format!("/{name}"))), "{name}");
        assert!(!is_settings_file(&uri(&format!("/{name}"))), "{name}");
    }
    assert!(!is_settings_file(&uri("/runtime.toml")));
    assert!(is_config_document(&uri("/line%202/fleet.toml")));
    assert!(!is_settings_file(&uri("/fleet.toml")));
    for name in ["fleet.toml.bak", "my-fleet.toml"] {
        assert!(!is_config_document(&uri(&format!("/{name}"))), "{name}");
    }
    assert!(is_config_document(&uri("/line%202/trust.toml")));
    assert!(!is_settings_file(&uri("/trust.toml")));
    assert!(!is_settings_file(&uri("/trust-lsp.toml/Main.st")));
    assert!(is_config_document(&uri("/runtime.toml")));
    assert!(is_config_document(&uri("/line%202/runtime.toml")));
    assert!(is_config_document(&uri("/io.toml")));
    assert!(is_config_document(&uri("/simulation.toml")));
    assert!(is_config_document(&uri("/line%202/ads.toml")));
    assert!(!is_config_document(&uri("/ads.toml.bak")));
    assert!(is_config_document(&uri("/line%202/opcua_client.toml")));
    assert!(!is_config_document(&uri("/opcua_client.toml.bak")));
    assert!(!is_config_document(&uri("/simulation.toml.orig")));
    assert!(!is_config_document(&uri("/io.toml.bak")));
    assert!(!is_config_document(&uri("/my-io.toml")));
    assert!(!is_config_document(&uri("/src/Main.st")));
    assert!(!is_config_document(&uri("/runtime.toml.bak")));
    assert!(!is_config_document(&uri("/runtime.toml/Main.st")));
    assert!(!is_config_document(
        &Url::parse("untitled:Untitled-1").expect("a URI")
    ));
}

/// The hover of a key gives the key's description, ends with the link to the file's reference
/// page, and covers the key's own characters, counted in UTF-16 as the client counts them, also
/// after letters that take more bytes. Wrong behaviour caught: a byte offset used as a column, so
/// that the hover misses the key or highlights the wrong characters.
#[test]
fn a_hover_describes_the_key_links_the_reference_and_covers_the_key() {
    let documents = ConfigDocuments::default();
    assert!(opened(&documents, "/runtime.toml", DOCUMENT));
    assert_eq!(
        hover_at(&documents, "/runtime.toml", 1, 3),
        Some((
            "**`runtime.mesh.connect`** · list of texts · optional".into(),
            true,
            range(1, 0, 7)
        ))
    );
    assert_eq!(
        hover_at(&documents, "/runtime.toml", 4, 32),
        Some((
            "**`runtime.observability.alerts[].variable`** · text · required".into(),
            true,
            range(4, 32, 40)
        ))
    );
    assert_eq!(hover_at(&documents, "/runtime.toml", 4, 31), None);
    assert_eq!(hover_at(&documents, "/runtime.toml", 1, 12), None);
}

/// An `io.toml` is described from `io.toml`'s own settings, and its hover links `io.toml`'s page of
/// the reference. Wrong behaviour caught: `io.toml` described from `runtime.toml`'s settings, where
/// `[io]` has no hover, or linked to the `runtime.toml` page.
#[test]
fn an_io_toml_is_described_from_its_own_settings_and_reference() {
    let documents = ConfigDocuments::default();
    assert!(opened(
        &documents,
        "/io.toml",
        "[io]\ndriver = \"loopback\"\n"
    ));
    let hover = documents
        .hover(&uri("/io.toml"), Position::new(1, 2))
        .expect("a hover on `driver`");
    let HoverContents::Markup(markup) = hover.contents else {
        panic!("a Markdown hover");
    };
    assert!(
        markup
            .value
            .starts_with("**`io.driver`** · text · optional\n\n"),
        "{}",
        markup.value
    );
    assert!(markup.value.ends_with(IO_REFERENCE), "{}", markup.value);
    assert_eq!(hover.range, Some(range(1, 0, 6)));
}

/// A `simulation.toml` is described from its own settings, and its hover links its page of the
/// reference: `time_scale` under `[simulation]`, and the heading `[[physics.joints]]`, which names
/// the list. Wrong behaviour caught: `simulation.toml` left undescribed, described from another
/// file's settings, or linked to another file's page.
#[test]
fn a_simulation_toml_is_described_from_its_own_settings_and_reference() {
    let documents = ConfigDocuments::default();
    let text = "[simulation]\ntime_scale = 8\n\n[[physics.joints]]\nid = \"axis-1\"\n";
    assert!(opened(&documents, "/simulation.toml", text));
    let described = |line, character| {
        let hover = documents
            .hover(&uri("/simulation.toml"), Position::new(line, character))
            .expect("a hover");
        let HoverContents::Markup(markup) = hover.contents else {
            panic!("a Markdown hover");
        };
        (markup.value, hover.range)
    };
    let (time_scale, time_scale_range) = described(1, 3);
    assert!(
        time_scale.starts_with("**`simulation.time_scale`** · whole number · optional\n\n"),
        "{time_scale}"
    );
    assert!(time_scale.ends_with(SIMULATION_REFERENCE), "{time_scale}");
    assert_eq!(time_scale_range, Some(range(1, 0, 10)));
    let (joints, joints_range) = described(3, 12);
    assert!(
        joints.starts_with("**`physics.joints`** · list of sections · optional\n\n"),
        "{joints}"
    );
    assert!(joints.ends_with(SIMULATION_REFERENCE), "{joints}");
    assert_eq!(joints_range, Some(range(3, 10, 16)));
}

/// A setting inside a `[[plants]]` entry is described below the list of plants: a parameter in the
/// entry's `[plants.parameters]` table, and the `address` of an inline table in its
/// `actuator_feedback_targets`. Wrong behaviour caught: a plant's setting left without a hover, or
/// named as if the list were one table.
#[test]
fn a_plants_settings_in_simulation_toml_are_described_below_the_list() {
    let documents = ConfigDocuments::default();
    let text = "[[plants]]\n\
                id = \"tank\"\n\
                model = \"first_order\"\n\
                command_sources = [\"%QL0\"]\n\
                feedback_targets = [\"%IL0\"]\n\
                actuator_feedback_targets = [{ address = \"%IL8\" }]\n\
                [plants.parameters]\n\
                time_constant_s = 5.0\n";
    assert!(opened(&documents, "/simulation.toml", text));
    let described = |line, character| {
        let hover = documents
            .hover(&uri("/simulation.toml"), Position::new(line, character))
            .expect("a hover");
        let HoverContents::Markup(markup) = hover.contents else {
            panic!("a Markdown hover");
        };
        (markup.value, hover.range)
    };
    let (time_constant, time_constant_range) = described(7, 3);
    assert!(
        time_constant
            .starts_with("**`plants[].parameters.time_constant_s`** · number · optional\n\n"),
        "{time_constant}"
    );
    assert!(
        time_constant.ends_with(SIMULATION_REFERENCE),
        "{time_constant}"
    );
    assert_eq!(time_constant_range, Some(range(7, 0, 15)));
    let (address, address_range) = described(5, 33);
    assert!(
        address.starts_with(
            "**`plants[].actuator_feedback_targets[].address`** · text · optional\n\n"
        ),
        "{address}"
    );
    assert_eq!(address_range, Some(range(5, 31, 38)));
}

/// In a real `simulation.toml`, a key under `[plants.actuator]` or `[plants.validity]` is named
/// below its plant, and a key of an entry of a plant's per-command actuators, written inline as the
/// examples write it or under `[[plants.actuators]]`, or of an entry of `[[plants.uncertainties]]`,
/// here in the file's later plants, is named as a key of an entry of that list, each with its
/// range and whether the entry must give it. Wrong behaviour caught: a key of a table nested in a
/// plant that has no hover, or an entry of a plant's list taken for a table of the file's first
/// plant.
#[test]
fn the_keys_of_a_plants_tables_in_simulation_toml_are_described_below_the_plant() {
    let documents = ConfigDocuments::default();
    let text = "[[plants]]\n\
                id = \"valve\"\n\
                [plants.actuator]\n\
                rate_up_per_s = 2.0\n\
                [plants.validity]\n\
                out_of_range = \"fault\"\n\
                [[plants]]\n\
                id = \"mixer\"\n\
                actuators = [{ minimum = 0.0 }, {}]\n\
                [[plants]]\n\
                id = \"pump\"\n\
                [[plants.actuators]]\n\
                kind = \"on-off\"\n\
                [[plants.actuators]]\n\
                lag_s = 1.0\n\
                [[plants.uncertainties]]\n\
                generator = \"sine\"\n";
    assert!(opened(&documents, "/simulation.toml", text));
    let described = |line, character| {
        let hover = documents
            .hover(&uri("/simulation.toml"), Position::new(line, character))
            .expect("a hover");
        let HoverContents::Markup(markup) = hover.contents else {
            panic!("a Markdown hover");
        };
        (markup.value, hover.range)
    };
    for (line, character, name, kind, start, end) in [
        (3, 3, "actuator.rate_up_per_s", "number · optional", 0, 13),
        (5, 3, "validity.out_of_range", "text · optional", 0, 12),
        (8, 16, "actuators[].minimum", "number · optional", 15, 22),
        (12, 1, "actuators[].kind", "text · optional", 0, 4),
        (14, 2, "actuators[].lag_s", "number · optional", 0, 5),
        (16, 4, "uncertainties[].generator", "text · required", 0, 9),
    ] {
        let (hover, hover_range) = described(line, character);
        let heading = format!("**`plants[].{name}`** · {kind}\n\n");
        assert!(hover.starts_with(&heading), "line {line}: {hover}");
        assert!(
            hover.ends_with(SIMULATION_REFERENCE),
            "line {line}: {hover}"
        );
        assert_eq!(hover_range, Some(range(line, start, end)), "line {line}");
    }
}

/// In a real `ads.toml`, a connection's key, a key of its `[[connections.points]]` entries, that
/// list's name in the heading, and a key of a point's inline `dimensions` are each named below
/// their list, with whether the entry must give them, and the hover links `ads.toml`'s page.
/// Wrong behaviour caught: `ads.toml` not described, a point's key taken for a key of the
/// connection, or a hover that links another file's page.
#[test]
fn the_keys_of_ads_toml_are_described_below_their_lists() {
    let documents = ConfigDocuments::default();
    let text = "[[connections]]\n\
                name = \"line1\"\n\
                target_net_id = \"5.23.91.12.1.1\"\n\
                transport = \"plain\"\n\
                [[connections.points]]\n\
                symbol = \"GVL.Temperatures\"\n\
                type = \"REAL\"\n\
                dimensions = [{ lower = 1, upper = 8 }]\n";
    assert!(opened(&documents, "/ads.toml", text));
    for (line, character, name, kind, start, end) in [
        (3, 2, "transport", "text · optional", 0, 9),
        (4, 15, "points", "list of sections · required", 14, 20),
        (6, 1, "points[].type", "text · required", 0, 4),
        (
            7,
            28,
            "points[].dimensions[].upper",
            "whole number · required",
            27,
            32,
        ),
    ] {
        let hover = documents
            .hover(&uri("/ads.toml"), Position::new(line, character))
            .expect("a hover");
        let HoverContents::Markup(markup) = hover.contents else {
            panic!("a Markdown hover");
        };
        let heading = format!("**`connections[].{name}`** · {kind}\n\n");
        assert!(
            markup.value.starts_with(&heading),
            "line {line}: {}",
            markup.value
        );
        assert!(
            markup.value.ends_with(ADS_REFERENCE),
            "line {line}: {}",
            markup.value
        );
        assert_eq!(hover.range, Some(range(line, start, end)), "line {line}");
    }
}

/// In a real `opcua_client.toml`, a connection's key, the `points` part of
/// `[[connections.points]]` and a point's keys are each named below their list, with whether the
/// entry must give them, and the hover links `opcua_client.toml`'s page. Wrong behaviour caught:
/// `opcua_client.toml` not described, a point's key taken for a key of the connection, `points`
/// called optional though the runtime refuses a connection without points, or a hover that links
/// another file's page.
#[test]
fn the_keys_of_opcua_client_toml_are_described_below_their_lists() {
    let documents = ConfigDocuments::default();
    let text = "[[connections]]\n\
                name = \"line1\"\n\
                endpoint_url = \"opc.tcp://192.168.10.20:4840\"\n\
                security_policy = \"basic256sha256\"\n\
                security_mode = \"sign_and_encrypt\"\n\
                [[connections.points]]\n\
                var = \"line1_setpoint\"\n\
                node_id = \"ns=2;s=Line1.Setpoint\"\n\
                type = \"real\"\n\
                access = \"read_write\"\n";
    assert!(opened(&documents, "/opcua_client.toml", text));
    for (line, character, name, kind, start, end) in [
        (3, 4, "security_policy", "text · optional", 0, 15),
        (5, 16, "points", "list of sections · required", 14, 20),
        (7, 3, "points[].node_id", "text · required", 0, 7),
        (9, 2, "points[].access", "text · optional", 0, 6),
    ] {
        let hover = documents
            .hover(&uri("/opcua_client.toml"), Position::new(line, character))
            .expect("a hover");
        let HoverContents::Markup(markup) = hover.contents else {
            panic!("a Markdown hover");
        };
        let heading = format!("**`connections[].{name}`** · {kind}\n\n");
        assert!(
            markup.value.starts_with(&heading),
            "line {line}: {}",
            markup.value
        );
        assert!(
            markup.value.ends_with(OPCUA_CLIENT_REFERENCE),
            "line {line}: {}",
            markup.value
        );
        assert_eq!(hover.range, Some(range(line, start, end)), "line {line}");
    }
}

/// In a real `trust-lsp.toml`, a package's key in an inline table of `[dependencies]` is named
/// below the package's name, a `[[libraries]]` key below its list, and a `[project]` key in its
/// table, each with whether the file must give it, and the hover links `trust-lsp.toml`'s page,
/// also when the file is named `.trust-lsp.toml`; the package's own name has none. Wrong behaviour
/// caught: the settings file not described, a package's `path` read as a key of `[dependencies]`,
/// a hover on the name that the user chose, or a hover that links another file's page.
#[test]
fn the_keys_of_the_settings_file_are_described_below_their_tables() {
    let documents = ConfigDocuments::default();
    let text = "[project]\n\
                include_paths = [\"src\"]\n\
                vendor_profile = \"codesys\"\n\
                [dependencies]\n\
                MyLib = { path = \"../my_lib\", version = \"1.0.0\" }\n\
                [[libraries]]\n\
                path = \"vendor/stubs\"\n";
    for file in ["/trust-lsp.toml", "/.trust-lsp.toml"] {
        assert!(opened(&documents, file, text), "{file}");
        for (line, character, name, kind, start, end) in [
            (2, 3, "project.vendor_profile", "text · optional", 0, 14),
            (4, 12, "dependencies.MyLib.path", "text · optional", 10, 14),
            (
                4,
                30,
                "dependencies.MyLib.version",
                "text · optional",
                30,
                37,
            ),
            (6, 1, "libraries[].path", "text · required", 0, 4),
        ] {
            let hover = documents
                .hover(&uri(file), Position::new(line, character))
                .expect("a hover");
            let HoverContents::Markup(markup) = hover.contents else {
                panic!("a Markdown hover");
            };
            let heading = format!("**`{name}`** · {kind}\n\n");
            assert!(
                markup.value.starts_with(&heading),
                "{file} line {line}: {}",
                markup.value
            );
            assert!(
                markup.value.ends_with(TRUST_LSP_REFERENCE),
                "{file} line {line}: {}",
                markup.value
            );
            assert_eq!(
                hover.range,
                Some(range(line, start, end)),
                "{file} line {line}"
            );
        }
        assert_eq!(
            documents.hover(&uri(file), Position::new(4, 2)),
            None,
            "{file}: the package's own name"
        );
    }
}

/// In a real `fleet.toml`, the `[[runtime]]` list is described at its heading and each key of an
/// entry below the list, with whether the entry must give it, and the hover links `fleet.toml`'s
/// page. Wrong behaviour caught: the fleet manifest not described, an entry's key read as a key of
/// the file's root, a required key shown as optional, or a hover that links another file's page.
#[test]
fn the_runtimes_of_fleet_toml_are_described_below_their_list() {
    let documents = ConfigDocuments::default();
    let text = "[[runtime]]\n\
                name = \"cell-1\"\n\
                path = \"cell-1\"\n\
                control_endpoint = \"tcp://127.0.0.1:19910\"\n\
                web_port = 19980\n";
    assert!(opened(&documents, "/fleet/fleet.toml", text));
    for (line, character, heading, start, end) in [
        (0, 4, "**`runtime`** · list of sections · optional", 2, 9),
        (1, 1, "**`runtime[].name`** · text · required", 0, 4),
        (2, 2, "**`runtime[].path`** · text · required", 0, 4),
        (
            3,
            10,
            "**`runtime[].control_endpoint`** · text · required",
            0,
            16,
        ),
        (
            4,
            3,
            "**`runtime[].web_port`** · whole number · required",
            0,
            8,
        ),
    ] {
        let hover = documents
            .hover(&uri("/fleet/fleet.toml"), Position::new(line, character))
            .expect("a hover");
        let HoverContents::Markup(markup) = hover.contents else {
            panic!("a Markdown hover");
        };
        assert!(
            markup.value.starts_with(&format!("{heading}\n\n")),
            "line {line}: {}",
            markup.value
        );
        assert!(
            markup.value.ends_with(FLEET_REFERENCE),
            "line {line}: {}",
            markup.value
        );
        assert_eq!(hover.range, Some(range(line, start, end)), "line {line}");
    }
    assert_eq!(
        documents.hover(&uri("/fleet/fleet.toml"), Position::new(1, 10)),
        None,
        "a value"
    );
}

/// In a real Rust-first `trust.toml`, a setting below a name that the user gives, a service's, a
/// task's, a global's or a measurement's, is named below that name, each with whether its table
/// must give it, and the hover links `trust.toml`'s page; the names themselves and a binding, whose
/// key is a variable's path, have none. Wrong behaviour caught: `trust.toml` not described, a
/// service's setting read as a key of `[services]`, a required key shown as optional, or a hover
/// on a name that the user chose.
#[test]
fn the_settings_of_trust_toml_are_named_below_the_names_that_the_user_gives() {
    let documents = ConfigDocuments::default();
    let text = "[rust]\n\
                crate = \".\"\n\
                [services.recipe]\n\
                heartbeat = \"500ms\"\n\
                [tasks.Fast]\n\
                interval = \"10ms\"\n\
                priority = 1\n\
                [globals]\n\
                LineSpeed = { type = \"REAL\", init = \"1.5\" }\n\
                [bindings]\n\
                \"Pal1.part_present\" = \"%IX0.0\"\n\
                [timing.measured]\n\
                \"FILTER_EMA\" = { \"x86_64\" = { longest = 31250, code = \"9c41\" } }\n";
    assert!(opened(&documents, "/cell/trust.toml", text));
    for (line, character, heading, start, end) in [
        (1, 2, "**`rust.crate`** · text · optional", 0, 5),
        (
            3,
            4,
            "**`services.recipe.heartbeat`** · text · required",
            0,
            9,
        ),
        (
            6,
            3,
            "**`tasks.Fast.priority`** · whole number · required",
            0,
            8,
        ),
        (
            8,
            15,
            "**`globals.LineSpeed.type`** · text · required",
            14,
            18,
        ),
        (
            9,
            3,
            "**`bindings`** · table of names and texts · optional",
            1,
            9,
        ),
        (
            12,
            32,
            "**`timing.measured.FILTER_EMA.x86_64.longest`** · whole number · required",
            30,
            37,
        ),
    ] {
        let hover = documents
            .hover(&uri("/cell/trust.toml"), Position::new(line, character))
            .expect("a hover");
        let HoverContents::Markup(markup) = hover.contents else {
            panic!("a Markdown hover");
        };
        assert!(
            markup.value.starts_with(&format!("{heading}\n\n")),
            "line {line}: {}",
            markup.value
        );
        assert!(
            markup.value.ends_with(TRUST_REFERENCE),
            "line {line}: {}",
            markup.value
        );
        assert_eq!(hover.range, Some(range(line, start, end)), "line {line}");
    }
    for (line, character, what) in [
        (2, 12, "a service's name"),
        (4, 8, "a task's name"),
        (8, 2, "a global's name"),
        (10, 3, "a binding's variable"),
    ] {
        assert_eq!(
            documents.hover(&uri("/cell/trust.toml"), Position::new(line, character)),
            None,
            "{what}"
        );
    }
}

/// A driver's setting in `io.toml` is described by the driver that its own entry names, and its
/// hover links `io.toml`'s page: the Modbus/TCP driver describes `unit_id`, and the same key in the
/// entry of `loopback`, which takes no settings, has no hover. Wrong behaviour caught: a driver's
/// settings without a hover, or one entry's driver describing another entry's settings.
#[test]
fn a_drivers_setting_in_io_toml_is_described_by_its_entrys_driver() {
    let documents = ConfigDocuments::default();
    let text = "[[io.drivers]]\nname = \"modbus-tcp\"\nparams = { unit_id = 2 }\n\n\
                [[io.drivers]]\nname = \"loopback\"\nparams = { unit_id = 3 }\n";
    assert!(opened(&documents, "/io.toml", text));
    let hover = documents
        .hover(&uri("/io.toml"), Position::new(2, 12))
        .expect("a hover on the Modbus/TCP driver's `unit_id`");
    let HoverContents::Markup(markup) = hover.contents else {
        panic!("a Markdown hover");
    };
    assert!(
        markup.value.starts_with(
            "**`io.drivers[].params.unit_id`** · whole number · optional\n\n\
             The unit identifier that every request carries"
        ),
        "{}",
        markup.value
    );
    assert!(markup.value.ends_with(IO_REFERENCE), "{}", markup.value);
    assert_eq!(hover.range, Some(range(2, 11, 18)));
    assert_eq!(
        documents.hover(&uri("/io.toml"), Position::new(6, 12)),
        None
    );
}

/// A point's setting in a list of sections below the single driver's `params` is named below the
/// list and described by the driver, with whether a point must give it. Wrong behaviour caught: a
/// point's `image_offset` in `[[io.params.input_points]]` without a hover, named without the `[]`
/// of its list, or shown as optional although a point without it is refused.
#[test]
fn a_points_setting_in_a_list_heading_is_described_by_the_driver() {
    let documents = ConfigDocuments::default();
    let text = "[io]\ndriver = \"modbus-tcp\"\n\n[[io.params.input_points]]\naddress = 4\n\
                image_offset = 0\n";
    assert!(opened(&documents, "/io.toml", text));
    let hover = documents
        .hover(&uri("/io.toml"), Position::new(5, 3))
        .expect("a hover on the point's `image_offset`");
    let HoverContents::Markup(markup) = hover.contents else {
        panic!("a Markdown hover");
    };
    assert!(
        markup.value.starts_with(
            "**`io.params.input_points[].image_offset`** · whole number · required\n\n\
             The byte of the input image where the point's value starts."
        ),
        "{}",
        markup.value
    );
    assert_eq!(hover.range, Some(range(5, 0, 12)));
}

/// The MQTT driver describes the settings of a table and of a list's entries below an entry's
/// `params`, written as sections of their own: the `[io.drivers.params.sparkplug]` heading and its
/// `group_id`, and `direction` in `[[io.drivers.params.mappings]]`, each in the entry that the
/// `[[io.drivers]]` heading before it begins, not the `loopback` entry after it. Wrong behaviour
/// caught: a table inside `params` or its setting without a hover, or a mapping's setting named
/// without the `[]` of its list or described by another entry's driver.
#[test]
fn an_mqtt_drivers_sections_are_described_by_the_driver() {
    let documents = ConfigDocuments::default();
    let text = "[[io.drivers]]\nname = \"mqtt\"\n\n[io.drivers.params]\n\
                broker = \"mqtt://127.0.0.1:1883\"\n\n[io.drivers.params.sparkplug]\n\
                group_id = \"plant\"\n\n[[io.drivers.params.mappings]]\ndirection = \"write\"\n\n\
                [[io.drivers]]\nname = \"loopback\"\n";
    assert!(opened(&documents, "/io.toml", text));
    for (position, starts, covers) in [
        (
            Position::new(6, 22),
            "**`io.drivers[].params.sparkplug`** · section · optional\n\n\
             The Sparkplug B edge node profile",
            range(6, 19, 28),
        ),
        (
            Position::new(7, 3),
            "**`io.drivers[].params.sparkplug.group_id`** · text · required\n\n\
             The Sparkplug group of the edge node",
            range(7, 0, 8),
        ),
        (
            Position::new(10, 3),
            "**`io.drivers[].params.mappings[].direction`** · text · required\n\n\
             `write` publishes the variable's value",
            range(10, 0, 9),
        ),
    ] {
        let hover = documents
            .hover(&uri("/io.toml"), position)
            .unwrap_or_else(|| panic!("a hover at {position:?}"));
        let HoverContents::Markup(markup) = hover.contents else {
            panic!("a Markdown hover");
        };
        assert!(markup.value.starts_with(starts), "{}", markup.value);
        assert!(markup.value.ends_with(IO_REFERENCE), "{}", markup.value);
        assert_eq!(hover.range, Some(covers));
    }
}

/// Through the hover, a `gpio` entry's settings, also in an `[[...inputs]]` heading, and the
/// settings of an entry that names its driver `ecat`, another name of `ethercat`, also inside an
/// inline list of modules, are described by each entry's own driver. Wrong behaviour caught: the
/// second entry's keys described by the first entry's driver, an alias that finds no settings, or
/// a key inside an inline list without a hover.
#[test]
fn gpio_and_ethercat_settings_are_described_by_their_drivers() {
    let documents = ConfigDocuments::default();
    let text = "[[io.drivers]]\nname = \"gpio\"\n\n[io.drivers.params]\nbackend = \"sysfs\"\n\n\
                [[io.drivers.params.inputs]]\naddress = \"%IX0.0\"\nline = 17\n\n\
                [[io.drivers]]\nname = \"ecat\"\n\
                params = { adapter = \"eth0\", modules = [{ model = \"EL2008\" }] }\n";
    assert!(opened(&documents, "/io.toml", text));
    for (position, starts, covers) in [
        (
            Position::new(4, 2),
            "**`io.drivers[].params.backend`** · text · optional\n\n\
             How the driver reaches the lines",
            range(4, 0, 7),
        ),
        (
            Position::new(8, 1),
            "**`io.drivers[].params.inputs[].line`** · whole number · required\n\n\
             The line's number, 0 to 4294967295",
            range(8, 0, 4),
        ),
        (
            Position::new(12, 13),
            "**`io.drivers[].params.adapter`** · text · optional\n\n\
             The network adapter that the EtherCAT bus is on",
            range(12, 11, 18),
        ),
        (
            Position::new(12, 44),
            "**`io.drivers[].params.modules[].model`** · text · required\n\n\
             The terminal's model",
            range(12, 42, 47),
        ),
    ] {
        let hover = documents
            .hover(&uri("/io.toml"), position)
            .unwrap_or_else(|| panic!("a hover at {position:?}"));
        let HoverContents::Markup(markup) = hover.contents else {
            panic!("a Markdown hover");
        };
        assert!(markup.value.starts_with(starts), "{}", markup.value);
        assert!(markup.value.ends_with(IO_REFERENCE), "{}", markup.value);
        assert_eq!(hover.range, Some(covers));
    }
}

/// Through the hover, the settings of an `analog`, a `pwm`, a `counter` and a `can` driver are
/// described by each entry's own driver: an analog output's `initial`, a PWM output's
/// `frequency_hz`, which an output must give, and a counter input's `edge`, each inside an inline
/// list; the CAN bus's `bitrate` in its `[io.drivers.params]` section, and a receive's
/// `timeout_ms` in a `[[io.drivers.params.receive]]` heading. Wrong behaviour caught: a key of
/// one of these drivers without a hover, or described by another entry's driver.
#[test]
fn analog_pwm_counter_and_can_settings_are_described_by_their_drivers() {
    let documents = ConfigDocuments::default();
    let text = "[[io.drivers]]\nname = \"analog\"\nparams = { outputs = [{ address = \"%QW0\", \
                line = \"DAC1\", initial = 1500 }] }\n\n\
                [[io.drivers]]\nname = \"pwm\"\nparams = { outputs = [{ address = \"%QW2\", \
                line = \"GPIO4\", frequency_hz = 1000 }] }\n\n\
                [[io.drivers]]\nname = \"counter\"\nparams = { inputs = [{ address = \"%ID0\", \
                line = \"GPIO5\", edge = \"both\" }] }\n\n\
                [[io.drivers]]\nname = \"can\"\n\n[io.drivers.params]\nline = \"can0\"\n\
                bitrate = 500000\n\n[[io.drivers.params.receive]]\nid = 0x181\n\
                address = \"%IB0\"\nlength = 8\ntimeout_ms = 100\n";
    assert!(opened(&documents, "/io.toml", text));
    for (position, starts, covers) in [
        (
            Position::new(2, 59),
            "**`io.drivers[].params.outputs[].initial`** · whole number · optional\n\n\
             The millivolts that the line is driven to",
            range(2, 57, 64),
        ),
        (
            Position::new(6, 60),
            "**`io.drivers[].params.outputs[].frequency_hz`** · whole number · required\n\n\
             The output's frequency in hertz",
            range(6, 58, 70),
        ),
        (
            Position::new(10, 58),
            "**`io.drivers[].params.inputs[].edge`** · text · optional\n\n\
             The edges of `line` that a `pulse` counter counts",
            range(10, 57, 61),
        ),
        (
            Position::new(17, 3),
            "**`io.drivers[].params.bitrate`** · whole number · required\n\n\
             The bus's bit rate in bit/s",
            range(17, 0, 7),
        ),
        (
            Position::new(23, 2),
            "**`io.drivers[].params.receive[].timeout_ms`** · whole number · optional\n\n\
             The milliseconds without the frame",
            range(23, 0, 10),
        ),
    ] {
        let hover = documents
            .hover(&uri("/io.toml"), position)
            .unwrap_or_else(|| panic!("a hover at {position:?}"));
        let HoverContents::Markup(markup) = hover.contents else {
            panic!("a Markdown hover");
        };
        assert!(markup.value.starts_with(starts), "{}", markup.value);
        assert!(markup.value.ends_with(IO_REFERENCE), "{}", markup.value);
        assert_eq!(hover.range, Some(covers));
    }
}

/// The client's changes reach the kept text, so a key typed after the document opened has a hover;
/// a change that does not fit the text leaves nothing to describe, and a closed document has no
/// hover. Wrong behaviour caught: a hover that describes the text as it was opened.
#[test]
fn changes_and_close_reach_the_hover() {
    let documents = ConfigDocuments::default();
    assert!(opened(&documents, "/runtime.toml", DOCUMENT));
    let change = |range: Option<Range>, text: &str| DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier {
            uri: uri("/runtime.toml"),
            version: 2,
        },
        content_changes: vec![TextDocumentContentChangeEvent {
            range,
            range_length: None,
            text: text.into(),
        }],
    };
    assert!(documents.change(&change(Some(range(1, 0, 0)), "enabled = true\n")));
    assert_eq!(
        hover_at(&documents, "/runtime.toml", 1, 0).map(|hover| hover.0),
        Some("**`runtime.mesh.enabled`** · `true` or `false` · optional".into())
    );
    assert_eq!(
        hover_at(&documents, "/runtime.toml", 2, 0).map(|hover| hover.0),
        Some("**`runtime.mesh.connect`** · list of texts · optional".into())
    );
    assert!(documents.change(&change(Some(range(40, 0, 0)), "x")));
    assert_eq!(hover_at(&documents, "/runtime.toml", 2, 0), None);

    assert!(opened(&documents, "/runtime.toml", DOCUMENT));
    assert!(documents.close(&uri("/runtime.toml")));
    assert_eq!(hover_at(&documents, "/runtime.toml", 1, 0), None);
}

/// A Structured Text source is left to the sources: the store does not take it, keeps no text of
/// it, and gives it no hover. Wrong behaviour caught: every document routed away from the analysis.
#[test]
fn a_source_is_left_to_the_sources() {
    let documents = ConfigDocuments::default();
    assert!(!opened(&documents, "/src/Main.st", "connect = 1\n"));
    assert_eq!(hover_at(&documents, "/src/Main.st", 0, 0), None);
    assert!(!documents.close(&uri("/src/Main.st")));
}

/// The server asks the client for what it serves on the configuration documents and for nothing
/// else: the opening, changes and closing of each `runtime.toml`, `io.toml`, `simulation.toml`,
/// `ads.toml`, `opcua_client.toml`, `fleet.toml`, `trust.toml` and settings file, by each of its
/// three names,
/// their changes sent as incremental edits (LSP's `TextDocumentSyncKind.Incremental`, 2) as the
/// sources' are, and hover on them, each under its own registration. Wrong behaviour caught: an
/// `io.toml`, a `simulation.toml`, an `ads.toml`, an `opcua_client.toml`, a `fleet.toml` or a
/// `.trust-lsp.toml` that the client never sends, or a configuration document for which truST also
/// offers formatting that does nothing, beside another extension's formatter.
#[test]
fn the_server_registers_the_documents_and_their_hover_only() {
    let selector = json!([
        { "scheme": "file", "pattern": "**/runtime.toml" },
        { "scheme": "file", "pattern": "**/io.toml" },
        { "scheme": "file", "pattern": "**/simulation.toml" },
        { "scheme": "file", "pattern": "**/ads.toml" },
        { "scheme": "file", "pattern": "**/opcua_client.toml" },
        { "scheme": "file", "pattern": "**/fleet.toml" },
        { "scheme": "file", "pattern": "**/trust.toml" },
        { "scheme": "file", "pattern": "**/trust-lsp.toml" },
        { "scheme": "file", "pattern": "**/.trust-lsp.toml" },
        { "scheme": "file", "pattern": "**/trustlsp.toml" }
    ]);
    let registrations = registrations();
    let requested: Vec<(&str, Option<&Value>)> = registrations
        .iter()
        .map(|registration| {
            (
                registration.method.as_str(),
                registration.register_options.as_ref(),
            )
        })
        .collect();
    assert_eq!(
        requested,
        [
            (
                "textDocument/didOpen",
                Some(&json!({ "documentSelector": selector }))
            ),
            (
                "textDocument/didChange",
                Some(&json!({ "documentSelector": selector, "syncKind": 2 }))
            ),
            (
                "textDocument/didClose",
                Some(&json!({ "documentSelector": selector }))
            ),
            (
                "textDocument/hover",
                Some(&json!({ "documentSelector": selector }))
            ),
        ]
    );
    let ids: FxHashSet<&str> = registrations
        .iter()
        .map(|registration| registration.id.as_str())
        .collect();
    assert_eq!(ids.len(), registrations.len());
}
