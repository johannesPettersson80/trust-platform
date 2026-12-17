//! The hover of a key in `runtime.toml` (specification 25 §12.2), in the layout that it gives: its
//! full name, the kind of value it takes, whether the file must give it, and its description
//! without its default; the values of a setting of fixed choices, each with what it means; the
//! settings of a section, one line each; and the default on a line of its own. Each expected text
//! is the runtime's description of the setting, written out by hand from the field that it reads
//! the setting into, and each value's meaning from the list of the setting's values beside its
//! check; each kind and requirement follows from that field's type.

use std::sync::LazyLock;

use serde_json::Value;

use super::{as_read, describe};

static SCHEMA: LazyLock<Value> = LazyLock::new(trust_runtime::config::runtime_toml_schema);

/// The hover of `path` as its reader sees it ([`as_read`]).
fn hover(path: &[&str]) -> Option<Vec<String>> {
    let path: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
    describe(&SCHEMA, &path).map(|hover| as_read(&hover))
}

fn shows(lines: &[&str]) -> Option<Vec<String>> {
    Some(lines.iter().map(|line| (*line).to_owned()).collect())
}

/// A heading's hover names the section, says whether the file must have it and what it is for,
/// and lists its settings, A to Z: `[runtime]` must be there, `[runtime.mesh]` may be left out, and
/// its default stands on the last line. Wrong behaviour caught: a section described as a setting,
/// every section called required or optional alike, or a heading without the settings it takes.
#[test]
fn a_section_says_what_it_is_for_and_whether_the_file_must_have_it() {
    assert_eq!(
        hover(&["runtime"]),
        shows(&[
            "**`runtime`** · section · required",
            "How this runtime instance executes: control, logging, retain, watchdog and fault \
             policy, plus the optional web, discovery, mesh, ADS, OPC UA and observability \
             interfaces.",
            "**Settings**",
            "- **`ads`** · section: The Beckhoff ADS client: loads the points described in \
             `ads.toml` and talks to the ADS devices they name. Default: off.",
            "- **`ads_server`** · section: The Beckhoff ADS server: lets external ADS clients \
             read, and where allowed write, selected globals of this runtime. Default: off.",
            "- **`cloud`** · section: Runtime Cloud policy: the profile, this runtime's site, the \
             rules for writes to other runtimes and the preferred links between runtimes.",
            "- **`control`** · section · required: How tools such as `trust-runtime ctl` and the \
             VS Code extension reach this runtime: the control endpoint, its access token and the \
             debug mode.",
            "- **`deploy`** · section: Rules for deployments sent to this runtime, such as \
             requiring a signature.",
            "- **`discovery`** · section: How this runtime announces itself on the local network \
             with mDNS and finds other runtimes. Default: discovery runs with its defaults.",
            "- **`enip`** · section: The EtherNet/IP client: reads and writes the tags of Logix \
             controllers, as described in `enip.toml`. Default: off.",
            "- **`events`** · section: The event store, where the runtime keeps its newest events. \
             Default: the default capacity.",
            "- **`execution_backend`** · text: No longer selects anything: every runtime runs the \
             compiled program, so leave it out.",
            "- **`fault`** · section · required: What the runtime does when the program faults.",
            "- **`identify`** · section: The output that `trust-runtime identify` blinks. Default: \
             no identify output.",
            "- **`log`** · section · required: How much the runtime writes to its log.",
            "- **`mesh`** · section: The runtime-to-runtime mesh, built on Zenoh: which values \
             this runtime publishes to its peers and which it takes from them. Default: the mesh \
             is off.",
            "- **`observability`** · section: The historian: the runtime records variables to a \
             history file, raises alerts and serves metrics in Prometheus format. Default: off.",
            "- **`opcua`** · section: The OPC UA server: publishes selected variables of this \
             runtime to OPC UA clients. Default: off.",
            "- **`opcua_client`** · section: The OPC UA client: reads selected nodes from external \
             OPC UA servers, as described in `opcua_client.toml`. Default: off.",
            "- **`openot`** · section: OpenOT telemetry: the runtime publishes records to a \
             shared-memory ring that OpenOT collectors read, and can store them in a database. \
             Default: off.",
            "- **`realtime`** · section: Linux real-time settings. Default: no real-time checks.",
            "- **`retain`** · section · required: How the values of `RETAIN` variables are kept \
             across a restart or a power loss.",
            "- **`s7`** · section: The Siemens S7 driver: reads and writes the points that \
             `s7.toml` describes in S7 CPUs, over PUT/GET. Default: off.",
            "- **`sockets`** · section: What the program's TCP and UDP blocks may reach: the \
             hosts and ports they may connect and send to, and the local ports they may listen and \
             receive on. Default: the blocks reach nothing.",
            "- **`tls`** · section: The certificate set that the web server and the mesh use for \
             TLS. Default: TLS is off.",
            "- **`trace`** · section: The flight recorder, which keeps the most recent cycles: a \
             fault then leaves a trace of what led to it. Default: no flight recorder.",
            "- **`watchdog`** · section · required: Supervises the scan time and acts when a scan \
             takes too long or hangs.",
            "- **`web`** · section: The built-in web server: the web interface, the runtime HMI at \
             `/hmi` and the web API. Default: the server runs with its defaults, on \
             `0.0.0.0:8080`.",
        ])
    );
    assert_eq!(
        hover(&["runtime", "mesh"]),
        shows(&[
            "**`runtime.mesh`** · section · optional",
            "The runtime-to-runtime mesh, built on Zenoh: which values this runtime publishes to \
             its peers and which it takes from them.",
            "**Settings**",
            "- **`auth_token`** · text: A shared secret that peers must present to join the mesh; \
             a peer with a missing or different token cannot join. Default: every runtime that \
             reaches the listen address can join.",
            "- **`connect`** · list of texts: The peers or routers to connect to, each written \
             `host:port`, `tcp://host:port`, `tls://host:port` or as a Zenoh locator such as \
             `tcp/host:port`. Default: none.",
            "- **`enabled`** · `true` or `false`: Whether the mesh runs. Default: `false`.",
            "- **`listen`** · text: The address and port the mesh listens on, written `host:port`; \
             a `client` does not listen. Default: `0.0.0.0:5200`.",
            "- **`plugin_versions`** · table of names and texts: The Zenoh plugins deployed with a \
             `router`, each written `name = \"version\"`. Default: none.",
            "- **`publish`** · list of texts: The values this runtime publishes to its peers, as \
             program variable paths such as `P1.LampOut`, or a member or array element such as \
             `Main.Tank.Level` or `Main.Levels[2]`. Default: none.",
            "- **`role`** · text: `\"peer\"`, `\"client\"` or `\"router\"`. Default: `\"peer\"`.",
            "- **`subscribe`** · table of names and texts: The values this runtime takes from \
             peers: each entry maps `\"<peer>:<path>\"` to a local variable path, such as \
             `\"PlcB:P1.LampOut\" = \"P1.RemoteLamp\"`. Default: none.",
            "- **`tls`** · `true` or `false`: Uses the certificate set of `[runtime.tls]` on mesh \
             connections, with no fallback to plain text. Default: `false`.",
            "- **`zenohd_version`** · text: The Zenoh version that you deploy, such as `1.7.2`. \
             Default: `1.7.2`.",
            "**Default:** the mesh is off.",
        ])
    );
}

/// `[runtime.sockets]` lists its two lists, and `listen`, whose entries are port numbers or texts
/// that name a port on one interface, says that it takes both kinds. Wrong behaviour caught: a list
/// of entries of two kinds shown without the kind of its entries, or a heading without the
/// settings it takes.
#[test]
fn the_sockets_heading_lists_its_lists_and_listen_takes_both_kinds() {
    assert_eq!(
        hover(&["runtime", "sockets"]),
        shows(&[
            "**`runtime.sockets`** · section · optional",
            "What the program's TCP and UDP blocks may reach: the hosts and ports they may connect \
             and send to, and the local ports they may listen and receive on. Anything else is \
             refused.",
            "**Settings**",
            "- **`connect`** · list of texts: The hosts and ports that the program's TCP clients \
             may connect to and its UDP sockets may send to, each written `\"<host>:<port>\"`. \
             Default: none.",
            "- **`listen`** · list of whole numbers or texts: The local ports that the program's \
             TCP servers may listen on and its UDP sockets may receive on: a port alone allows it \
             on every interface, and `\"<IPv4 address>:<port>\"` only on the interface with that \
             address. Default: none.",
            "**Default:** the blocks reach nothing.",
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
            "Whether the mesh runs.",
            "**Default:** `false`",
        ])
    );
    assert_eq!(
        hover(&["runtime", "mesh", "connect"]),
        shows(&[
            "**`runtime.mesh.connect`** · list of texts · optional",
            "The peers or routers to connect to, each written `host:port`, `tcp://host:port`, \
             `tls://host:port` or as a Zenoh locator such as `tcp/host:port`. The mesh links only \
             to these and to runtimes that connect to it.",
            "**Default:** none.",
        ])
    );
    assert_eq!(
        hover(&["runtime", "realtime", "cpu_affinity"]),
        shows(&[
            "**`runtime.realtime.cpu_affinity`** · list of whole numbers · optional",
            "The CPU numbers that the runtime pins its scan thread to, such as `[2, 3]`, each at \
             most once. Ignored unless `enabled = true`.",
            "**Default:** no pinning.",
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
             `CONFIGURATION`.",
            "**Settings of each entry**",
            "- **`interval_ms`** · whole number · required: The task's interval, in milliseconds.",
            "- **`name`** · text · required: The name of the task.",
            "- **`priority`** · whole number · required: The task's priority, 0 to 255.",
            "- **`programs`** · list of texts · required: The program instances of the task.",
            "- **`single`** · text: The name of the task's `SINGLE` event input, if it has one.",
            "**Default:** none.",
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
            "What the user may do. An `engineer` may do whatever an `operator` may.",
            "**Values**",
            "- **`\"viewer\"`**: Sees the pages and their values.",
            "- **`\"operator\"`**: Also uses the controls for an operator, and writes the points \
             that an `operator` may write.",
            "- **`\"engineer\"`**: Whatever an `operator` may, and what needs an engineer, such as \
             writing the points that only an `engineer` may write and changing settings.",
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
             resource name, or `<site>/<resource>` in another site.",
            "**Default:** none.",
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
