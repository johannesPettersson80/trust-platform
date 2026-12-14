//! The runtime's refusal of a configuration file's text, which the language server shows while the
//! file is typed (specification 14 §6.6.12; specification 25 §12.3): TOML's message and the bytes
//! that TOML's reading names, or the runtime's message for a setting's value, while the message
//! for the file on disk stays as it was.

use super::*;
use crate::config::tests::runtime_toml;
use crate::config::{
    validate_io_toml_text, validate_opcua_client_toml_text, validate_runtime_toml_text,
    validate_simulation_toml_text,
};

/// The bytes of the first `needle` in `text`.
fn bytes_of(text: &str, needle: &str) -> Range<usize> {
    let start = text.find(needle).expect(needle);
    start..start + needle.len()
}

/// `runtime_toml()` with its `[resource]` scan interval line replaced by `line`.
fn runtime_toml_with(line: &str) -> String {
    let text = runtime_toml();
    assert_eq!(text.matches("cycle_interval_ms = 100\n").count(), 1);
    text.replacen("cycle_interval_ms = 100\n", line, 1)
}

/// The minimal `runtime.toml` of its reference page (`docs/public/reference/config/runtime-toml.md`),
/// which the VS Code test of the errors while typing starts from.
const MINIMAL_RUNTIME_TOML: &str = "[bundle]\nversion = 1\n\n[resource]\nname = \"main\"\n\
                                    cycle_interval_ms = 100\n\n[runtime.control]\n\
                                    mode = \"production\"\n\n[runtime.log]\nlevel = \"info\"\n\n\
                                    [runtime.retain]\nmode = \"none\"\nsave_interval_ms = 1000\n\n\
                                    [runtime.watchdog]\nenabled = false\ntimeout_ms = 5000\n\
                                    action = \"halt\"\n\n[runtime.fault]\npolicy = \"halt\"\n";

/// The runtime takes a valid file, so no error shows in it: a full one, the reference page's
/// minimal one and an `io.toml` with one driver. Wrong behaviour caught: an error shown in a file
/// that Compile and Start take.
#[test]
fn a_file_that_the_runtime_takes_has_no_refusal() {
    assert_eq!(runtime_toml_refusal(&runtime_toml()), None);
    assert_eq!(runtime_toml_refusal(MINIMAL_RUNTIME_TOML), None);
    assert_eq!(
        io_toml_refusal("[[io.drivers]]\nname = \"loopback\"\n"),
        None
    );
}

/// A text without its closing `"` is refused where TOML's reading stops, at the end of its line,
/// with TOML's message; the runtime's message for the file on disk still names the file, the line
/// and the column. Wrong behaviour caught: the error placed elsewhere, or the message for the file
/// on disk changed by the split of the reading.
#[test]
fn a_text_that_is_not_toml_is_refused_where_the_reading_stops() {
    let text = runtime_toml().replacen("name = \"main\"\n", "name = \"main\n", 1);
    let end = text.find("name = \"main\n").expect("the line") + "name = \"main".len();
    assert_eq!(
        runtime_toml_refusal(&text),
        Some(ConfigRefusal {
            message: "invalid basic string, expected `\"`".into(),
            span: Some(end..end),
        })
    );
    let disk = validate_runtime_toml_text(&text)
        .expect_err("the runtime refuses the file")
        .to_string();
    assert!(
        disk.starts_with("invalid config 'runtime.toml: TOML parse error at line 6, column 13"),
        "{disk}"
    );
    assert!(disk.contains("invalid basic string"), "{disk}");
}

/// A key that the file does not take is refused on the key, a value of the wrong kind on the
/// value, and a setting that a table leaves out on the table's heading. Wrong behaviour caught:
/// TOML's bytes lost, so that the error marks no place, or the wrong one.
#[test]
fn toml_names_the_key_the_value_or_the_heading() {
    let misspelt = runtime_toml_with("cycle_intervall_ms = 100\n");
    let refusal = runtime_toml_refusal(&misspelt).expect("a refusal");
    assert!(
        refusal
            .message
            .starts_with("unknown field `cycle_intervall_ms`, expected one of"),
        "{}",
        refusal.message
    );
    assert_eq!(
        refusal.span,
        Some(bytes_of(&misspelt, "cycle_intervall_ms"))
    );

    let text = runtime_toml_with("cycle_interval_ms = \"ten\"\n");
    assert_eq!(
        runtime_toml_refusal(&text),
        Some(ConfigRefusal {
            message: "invalid type: string \"ten\", expected u64".into(),
            span: Some(bytes_of(&text, "\"ten\"")),
        })
    );

    let left_out = runtime_toml_with("");
    assert_eq!(
        runtime_toml_refusal(&left_out),
        Some(ConfigRefusal {
            message: "missing field `cycle_interval_ms`".into(),
            span: Some(bytes_of(&left_out, "[resource]")),
        })
    );
}

/// A refusal of a setting's value is the runtime's message without the file's name before it, and
/// names no bytes; for the file on disk, the message still begins with the file's name. Wrong
/// behaviour caught: the file's name repeated in an error in the file itself, or the message for
/// the file on disk changed.
#[test]
fn a_refused_value_is_the_runtimes_message() {
    let text = runtime_toml_with("cycle_interval_ms = 0\n");
    assert_eq!(
        runtime_toml_refusal(&text),
        Some(ConfigRefusal {
            message: "resource.cycle_interval_ms must be >= 1".into(),
            span: None,
        })
    );
    assert_eq!(
        validate_runtime_toml_text(&text)
            .expect_err("the runtime refuses the file")
            .to_string(),
        "invalid config 'runtime.toml: resource.cycle_interval_ms must be >= 1'"
    );

    let io = "[[io.drivers]]\nname = \"loopback\"\n\n[[io.drivers]]\nname = \"\"\n";
    assert_eq!(
        io_toml_refusal(io),
        Some(ConfigRefusal {
            message: "io.drivers[1].name must not be empty".into(),
            span: None,
        })
    );
    assert_eq!(
        validate_io_toml_text(io)
            .expect_err("the runtime refuses the file")
            .to_string(),
        "invalid config 'io.toml: io.drivers[1].name must not be empty'"
    );
}

/// One ADS connection, named `name`, with one point bound to `var`.
fn ads_connection(name: &str, var: &str) -> String {
    format!(
        "[[connections]]\nname = \"{name}\"\ntarget_net_id = \"5.23.91.12.1.1\"\n\
         host = \"192.0.2.10\"\n\n[[connections.points]]\nsymbol = \"MAIN.Ready\"\n\
         var = \"{var}\"\ntype = \"BOOL\"\naccess = \"read\"\n\n"
    )
}

/// `ads.toml` and `opcua_client.toml` are refused as the runtime refuses them on disk, whose
/// messages name no file before a refusal of a value: TOML's bytes for a key that the file does
/// not take, and the runtime's message for a value. Wrong behaviour caught: a file's name added to
/// the runtime's message on disk, or TOML's bytes lost for these files.
#[test]
fn ads_and_opc_ua_client_files_are_refused_as_on_disk() {
    let taken = ads_connection("line-a", "ready_a");
    assert_eq!(ads_toml_refusal(&taken), None);
    let twice = format!("{taken}{}", ads_connection("line-a", "ready_b"));
    assert_eq!(
        ads_toml_refusal(&twice),
        Some(ConfigRefusal {
            message: "ADS connection name 'line-a' must be unique".into(),
            span: None,
        })
    );
    assert_eq!(
        crate::ads::parse_ads_toml(&twice)
            .expect_err("the runtime refuses the file")
            .to_string(),
        "invalid config 'ADS connection name 'line-a' must be unique'"
    );
    let misspelt = taken.replacen("host =", "hots =", 1);
    let refusal = ads_toml_refusal(&misspelt).expect("a refusal");
    assert!(
        refusal.message.starts_with("unknown field `hots`"),
        "{}",
        refusal.message
    );
    assert_eq!(refusal.span, Some(bytes_of(&misspelt, "hots")));

    let none = "connections = []\n";
    assert_eq!(
        opcua_client_toml_refusal(none),
        Some(ConfigRefusal {
            message: "opcua_client.toml requires at least one [[connections]] entry".into(),
            span: None,
        })
    );
    assert_eq!(
        validate_opcua_client_toml_text(none)
            .expect_err("the runtime refuses the file")
            .to_string(),
        "invalid config 'opcua_client.toml requires at least one [[connections]] entry'"
    );
    assert_eq!(
        opcua_client_toml_refusal(""),
        Some(ConfigRefusal {
            message: "missing field `connections`".into(),
            span: Some(0..0),
        })
    );
}

/// A `simulation.toml` with the tank of the example `hmi_tank_level`, whose command is `command`.
fn simulation_toml_with_command(command: &str) -> String {
    format!(
        "[simulation]\nenabled = true\n\n[[plants]]\nid = \"tank\"\nmodel = \"gravity_tank\"\n\
         command_sources = [\"{command}\"]\nfeedback_targets = [\"%IL0\"]\n\
         initial_state = [1.5]\ninitial_input = [0.0245]\n\n[plants.parameters]\narea_m2 = 0.2\n\
         outflow_coefficient_m2_sqrt_m_per_s = 0.02\n"
    )
}

/// Specification 11 §6.8.1c and specification 25 §12.3: `trust-runtime check` and the editor read
/// `simulation.toml` as the simulation reads it when it starts. A file that it takes has no
/// refusal; `seed = -1`, which is neither a whole number from 0 nor a text (specification 46
/// §3.1), is refused where TOML's reading names it, on the value; a plant's command that is neither
/// an address nor a program variable is refused in the simulation's words, which quote the text,
/// so that the editor marks it; and the message for the file on disk still names the file, the
/// line and the column. Wrong behaviour caught: the file taken unread, TOML's bytes lost, the
/// plant's text not quoted, or the message for the file on disk changed by the split of the
/// reading.
#[test]
fn the_simulation_refuses_its_file_as_it_does_when_it_starts() {
    assert_eq!(
        simulation_toml_refusal(&simulation_toml_with_command("%QL0")),
        None
    );

    let seed = "[simulation]\nseed = -1\n";
    assert_eq!(
        simulation_toml_refusal(seed),
        Some(ConfigRefusal {
            message: "simulation.seed must be an integer from 0 to 18446744073709551615 or \
                      'random'"
                .into(),
            span: Some(bytes_of(seed, "-1")),
        })
    );
    let disk = validate_simulation_toml_text(seed)
        .expect_err("the simulation refuses the file")
        .to_string();
    assert!(
        disk.starts_with(
            "invalid config 'simulation.toml: invalid simulation config: TOML parse error at line \
             2, column 8"
        ),
        "{disk}"
    );

    let element = simulation_toml_with_command("Main.Levels[1]");
    let message = "plant command is neither an address nor a program variable: 'Main.Levels[1]'";
    assert_eq!(
        simulation_toml_refusal(&element),
        Some(ConfigRefusal {
            message: message.into(),
            span: None,
        })
    );
    assert_eq!(
        validate_simulation_toml_text(&element)
            .expect_err("the simulation refuses the file")
            .to_string(),
        format!("invalid config '{message}'")
    );
}
