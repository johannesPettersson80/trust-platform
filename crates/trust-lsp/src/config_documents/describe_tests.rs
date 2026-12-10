//! The hover of a key in `runtime.toml` (specification 25 §12.2): its full name, the kind of value
//! it takes, whether the file must give it, and its description. Each expected text is the
//! runtime's description of the setting, written out by hand from the field that it reads the
//! setting into; each kind and requirement follows from that field's type.

use std::sync::LazyLock;

use serde_json::Value;

use super::describe;

static SCHEMA: LazyLock<Value> = LazyLock::new(trust_runtime::config::runtime_toml_schema);

/// The hover of `path` as its reader sees it: its paragraphs, each with its line breaks read as
/// spaces, as Markdown shows them.
fn hover(path: &[&str]) -> Option<Vec<String>> {
    let path: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
    describe(&SCHEMA, &path).map(|hover| {
        hover
            .split("\n\n")
            .map(|paragraph| paragraph.split('\n').collect::<Vec<_>>().join(" "))
            .collect()
    })
}

fn shows(lines: &[&str]) -> Option<Vec<String>> {
    Some(lines.iter().map(|line| (*line).to_owned()).collect())
}

/// A heading's hover names the section, says whether the file must have it, and says what it is
/// for: `[runtime]` must be there, `[runtime.mesh]` may be left out. Wrong behaviour caught: a
/// section described as a setting, or every section called required or optional alike.
#[test]
fn a_section_says_what_it_is_for_and_whether_the_file_must_have_it() {
    assert_eq!(
        hover(&["runtime"]),
        shows(&[
            "**`runtime`** · section · required",
            "How this runtime instance executes: control, logging, retain, watchdog and fault \
             policy, plus the optional web, discovery, mesh, ADS, OPC UA and observability \
             interfaces.",
        ])
    );
    assert_eq!(
        hover(&["runtime", "mesh"]),
        shows(&[
            "**`runtime.mesh`** · section · optional",
            "The runtime-to-runtime mesh, built on Zenoh: which values this runtime publishes to \
             its peers and which it takes from them. Absent: the mesh is off.",
        ])
    );
}

/// A setting's hover gives its kind of value: text, whole number, number, `true` or `false`, or a
/// list of one of these. Wrong behaviour caught: a number shown as a whole number, an optional
/// setting shown as required, or a list without the kind of its entries.
#[test]
fn a_setting_gives_its_kind_and_whether_the_file_must_give_it() {
    assert_eq!(
        hover(&["bundle", "version"]),
        shows(&[
            "**`bundle.version`** · whole number · required",
            "The format version of this file. Write `1`; any other value is refused.",
        ])
    );
    assert_eq!(
        hover(&["runtime", "mesh", "enabled"]),
        shows(&[
            "**`runtime.mesh.enabled`** · `true` or `false` · optional",
            "Whether the mesh runs. Absent: `false`.",
        ])
    );
    assert_eq!(
        hover(&["runtime", "mesh", "connect"]),
        shows(&[
            "**`runtime.mesh.connect`** · list of texts · optional",
            "The peers or routers to connect to, each written `host:port`, `tcp://host:port`, \
             `tls://host:port` or as a Zenoh locator such as `tcp/host:port`. The mesh links only \
             to these and to runtimes that connect to it. Absent: none.",
        ])
    );
    assert_eq!(
        hover(&["runtime", "realtime", "cpu_affinity"]),
        shows(&[
            "**`runtime.realtime.cpu_affinity`** · list of whole numbers · optional",
            "The CPU numbers that the runtime pins its scan thread to, such as `[2, 3]`, each at \
             most once. Ignored unless `enabled = true`. Absent: no pinning.",
        ])
    );
}

/// A list of sections, a heading `[[...]]` or an array of inline tables, is a list of sections, and
/// a setting in one of its entries is named below the list with `[]`, as the runtime's messages
/// name it; it is required where each entry must give it. Wrong behaviour caught: an entry's
/// setting not found under its list, or named as if the list were one section.
#[test]
fn a_setting_in_a_list_of_sections_is_named_below_the_list() {
    assert_eq!(
        hover(&["resource", "tasks"]),
        shows(&[
            "**`resource.tasks`** · list of sections · optional",
            "Task entries that the runtime checks but does not apply: the program's tasks, with \
             their intervals, priorities and programs, come from the `TASK` declarations of its \
             `CONFIGURATION`. Absent: none.",
        ])
    );
    assert_eq!(
        hover(&["resource", "tasks", "name"]),
        shows(&[
            "**`resource.tasks[].name`** · text · required",
            "The name of the task. Not empty.",
        ])
    );
    assert_eq!(
        hover(&["runtime", "cloud", "wan", "allow_write", "action"]),
        shows(&[
            "**`runtime.cloud.wan.allow_write[].action`** · text · required",
            "The write action to allow: `cfg_apply` or `cmd_invoke`.",
        ])
    );
    assert_eq!(
        hover(&["runtime", "observability", "alerts", "above"]),
        shows(&[
            "**`runtime.observability.alerts[].above`** · number · optional",
            "Raises the alert when the value goes above this number. Set `above`, `below` or both.",
        ])
    );
    assert_eq!(
        hover(&["runtime", "web", "hmi", "user", "role"]),
        shows(&[
            "**`runtime.web.hmi.user[].role`** · text · required",
            "What the user may do: `viewer`, `operator` or `engineer`. An `engineer` may do \
             whatever an `operator` may.",
        ])
    );
}

/// A table whose keys the user names, the mesh's `subscribe`, is a table of names and texts, and a
/// name in it is no setting, so it has no hover. Wrong behaviour caught: the user's own name
/// described as if it were a setting, or the table shown as a section of settings.
#[test]
fn a_table_of_names_is_described_and_a_name_in_it_is_not() {
    assert_eq!(
        hover(&["runtime", "mesh", "subscribe"]),
        shows(&[
            "**`runtime.mesh.subscribe`** · table of names and texts · optional",
            "The values this runtime takes from peers: each entry maps `\"<peer>:<path>\"` to a \
             local variable path, such as `\"PlcB:P1.LampOut\" = \"P1.RemoteLamp\"`. A peer is its \
             resource name, or `<site>/<resource>` in another site. Absent: none.",
        ])
    );
    assert_eq!(
        hover(&["runtime", "mesh", "subscribe", "PlcB:P1.LampOut"]),
        None
    );
}

/// A key that the file does not accept has no hover: a misspelt setting, an unknown section, a key
/// below a setting that holds a value, and no key at all. Wrong behaviour caught: a misspelt key
/// described as if the runtime read it.
#[test]
fn a_key_that_the_file_does_not_accept_has_no_hover() {
    assert_eq!(hover(&["runtime", "mesh", "enab"]), None);
    assert_eq!(hover(&["runtime", "nonsense"]), None);
    assert_eq!(hover(&["nonsense"]), None);
    assert_eq!(hover(&["bundle", "version", "major"]), None);
    assert_eq!(hover(&[]), None);
}
