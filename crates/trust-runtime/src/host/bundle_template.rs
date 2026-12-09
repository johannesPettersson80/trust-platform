//! Bundle template rendering helpers for setup and wizards.

use smol_str::SmolStr;

use crate::config::IoDriverConfig;

/// Template for an io.toml file.
#[derive(Debug, Clone)]
pub struct IoConfigTemplate {
    /// Driver configurations.
    pub drivers: Vec<IoDriverTemplate>,
    /// Optional safe state entries.
    pub safe_state: Vec<(String, String)>,
}

/// Single I/O driver template.
#[derive(Debug, Clone)]
pub struct IoDriverTemplate {
    /// Driver name.
    pub name: String,
    /// Driver parameters.
    pub params: toml::Value,
}

/// Build a default io.toml template for a driver.
pub fn build_io_config_auto(driver: &str) -> anyhow::Result<IoConfigTemplate> {
    if !matches!(
        driver,
        "loopback" | "gpio" | "modbus-tcp" | "simulated" | "mqtt" | "ethercat"
    ) {
        anyhow::bail!("unknown driver '{driver}'");
    }
    let safe_state = vec![("%QX0.0".to_string(), "FALSE".to_string())];
    if driver.eq_ignore_ascii_case("gpio") {
        let mut params = toml::map::Map::new();
        params.insert(
            "backend".into(),
            toml::Value::String("libgpiod".to_string()),
        );
        params.insert(
            "chip".into(),
            toml::Value::String("/dev/gpiochip0".to_string()),
        );
        let inputs = toml::Value::Array(vec![toml::Value::Table(toml::map::Map::from_iter([
            ("address".into(), toml::Value::String("%IX0.0".to_string())),
            ("line".into(), toml::Value::Integer(17)),
        ]))]);
        let outputs = toml::Value::Array(vec![toml::Value::Table(toml::map::Map::from_iter([
            ("address".into(), toml::Value::String("%QX0.0".to_string())),
            ("line".into(), toml::Value::Integer(27)),
        ]))]);
        params.insert("inputs".into(), inputs);
        params.insert("outputs".into(), outputs);
        return Ok(IoConfigTemplate {
            drivers: vec![IoDriverTemplate {
                name: "gpio".to_string(),
                params: toml::Value::Table(params),
            }],
            safe_state,
        });
    }
    if driver.eq_ignore_ascii_case("modbus-tcp") {
        let mut params = toml::map::Map::new();
        params.insert(
            "address".into(),
            toml::Value::String("127.0.0.1:502".to_string()),
        );
        params.insert("unit_id".into(), toml::Value::Integer(1));
        params.insert("input_start".into(), toml::Value::Integer(0));
        params.insert("output_start".into(), toml::Value::Integer(0));
        params.insert("timeout_ms".into(), toml::Value::Integer(500));
        params.insert("on_error".into(), toml::Value::String("fault".to_string()));
        return Ok(IoConfigTemplate {
            drivers: vec![IoDriverTemplate {
                name: "modbus-tcp".to_string(),
                params: toml::Value::Table(params),
            }],
            safe_state,
        });
    }
    if driver.eq_ignore_ascii_case("simulated") {
        return Ok(IoConfigTemplate {
            drivers: vec![IoDriverTemplate {
                name: "simulated".to_string(),
                params: toml::Value::Table(toml::map::Map::new()),
            }],
            safe_state,
        });
    }
    if driver.eq_ignore_ascii_case("mqtt") {
        let mut params = toml::map::Map::new();
        params.insert(
            "broker".into(),
            toml::Value::String("127.0.0.1:1883".to_string()),
        );
        params.insert(
            "topic_in".into(),
            toml::Value::String("trust/io/in".to_string()),
        );
        params.insert(
            "topic_out".into(),
            toml::Value::String("trust/io/out".to_string()),
        );
        params.insert("reconnect_ms".into(), toml::Value::Integer(500));
        params.insert("keep_alive_s".into(), toml::Value::Integer(5));
        params.insert("allow_insecure_remote".into(), toml::Value::Boolean(false));
        return Ok(IoConfigTemplate {
            drivers: vec![IoDriverTemplate {
                name: "mqtt".to_string(),
                params: toml::Value::Table(params),
            }],
            safe_state,
        });
    }
    if driver.eq_ignore_ascii_case("ethercat") {
        let mut params = toml::map::Map::new();
        params.insert("adapter".into(), toml::Value::String("mock".to_string()));
        params.insert("timeout_ms".into(), toml::Value::Integer(250));
        params.insert("cycle_warn_ms".into(), toml::Value::Integer(5));
        params.insert("on_error".into(), toml::Value::String("fault".to_string()));
        params.insert(
            "modules".into(),
            toml::Value::Array(vec![
                toml::Value::Table(toml::map::Map::from_iter([
                    ("model".into(), toml::Value::String("EK1100".to_string())),
                    ("slot".into(), toml::Value::Integer(0)),
                ])),
                toml::Value::Table(toml::map::Map::from_iter([
                    ("model".into(), toml::Value::String("EL1008".to_string())),
                    ("slot".into(), toml::Value::Integer(1)),
                    ("channels".into(), toml::Value::Integer(8)),
                ])),
                toml::Value::Table(toml::map::Map::from_iter([
                    ("model".into(), toml::Value::String("EL2008".to_string())),
                    ("slot".into(), toml::Value::Integer(2)),
                    ("channels".into(), toml::Value::Integer(8)),
                ])),
            ]),
        );
        return Ok(IoConfigTemplate {
            drivers: vec![IoDriverTemplate {
                name: "ethercat".to_string(),
                params: toml::Value::Table(params),
            }],
            safe_state,
        });
    }
    Ok(IoConfigTemplate {
        drivers: vec![IoDriverTemplate {
            name: "loopback".to_string(),
            params: toml::Value::Table(toml::map::Map::new()),
        }],
        safe_state,
    })
}

/// Render a default runtime.toml file.
#[must_use]
pub fn render_runtime_toml(resource_name: &SmolStr, cycle_ms: u64) -> String {
    format!(
        "[bundle]\nversion = 1\n\n[resource]\nname = \"{resource_name}\"\ncycle_interval_ms = {cycle_ms}\n\n[runtime.control]\nmode = \"production\"\ndebug_enabled = false\n\n[runtime.web]\nenabled = true\nlisten = \"0.0.0.0:8080\"\nauth = \"local\"\ntls = false\n\n[runtime.tls]\nmode = \"disabled\"\nrequire_remote = false\n\n[runtime.discovery]\nenabled = true\nservice_name = \"truST\"\nadvertise = true\ninterfaces = [\"eth0\", \"wlan0\"]\n\n[runtime.mesh]\nenabled = false\nrole = \"peer\"\nlisten = \"0.0.0.0:5200\"\nconnect = []\ntls = false\nzenohd_version = \"1.7.2\"\nplugin_versions = {{}}\npublish = []\n\n[runtime.cloud]\nprofile = \"dev\"\n\n[runtime.cloud.wan]\nallow_write = []\n\n[runtime.realtime]\nenabled = false\nrequire_preempt_rt_kernel = false\nlock_memory = false\nscheduler = \"other\"\npriority = 70\ncpu_affinity = []\nstrict = false\n\n[runtime.openot]\nenabled = false\npath = \"openot.shm\"\ncapacity = 4096\nfence_mode = \"fenced\"\nallow_unfenced_for_proof = false\nsource = \"heartbeat\"\n\n[runtime.opcua_client]\nenabled = false\nconfig_path = \"opcua_client.toml\"\npoll_interval_ms = 250\n\n[runtime.opcua]\nenabled = false\nlisten = \"0.0.0.0:4840\"\nendpoint_path = \"/\"\nnamespace_uri = \"urn:trust:runtime\"\npublish_interval_ms = 250\nmax_nodes = 128\nexpose = []\nsecurity_policy = \"basic256sha256\"\nsecurity_mode = \"sign_and_encrypt\"\nallow_anonymous = false\n\n[runtime.observability]\nenabled = false\nsample_interval_ms = 1000\nmode = \"all\"\ninclude = []\nhistory_path = \"history/historian.jsonl\"\nmax_entries = 20000\nprometheus_enabled = true\nprometheus_path = \"/metrics\"\n\n[runtime.log]\nlevel = \"info\"\n\n[runtime.retain]\nmode = \"file\"\npath = \"retain.bin\"\nsave_interval_ms = 1000\n\n[runtime.watchdog]\nenabled = false\ntimeout_ms = 5000\naction = \"halt\"\n\n[runtime.fault]\npolicy = \"halt\"\n"
    )
}

/// Render an io.toml file from a template.
#[must_use]
pub fn render_io_toml(config: &IoConfigTemplate) -> String {
    let drivers = config
        .drivers
        .iter()
        .map(|driver| IoDriverConfig {
            name: SmolStr::new(&driver.name),
            params: driver.params.clone(),
            enabled: true,
        })
        .collect::<Vec<_>>();
    render_io_drivers(&drivers, &config.safe_state)
}

/// Renders `io.toml` for `drivers` and `safe_state`: one enabled driver as `driver` and `params`,
/// every other set of drivers as `[[io.drivers]]` entries, where a disabled driver keeps
/// `enabled = false` (specification 11, I/O configuration routes).
pub(crate) fn render_io_drivers(
    drivers: &[IoDriverConfig],
    safe_state: &[(String, String)],
) -> String {
    let mut root = toml::map::Map::new();
    let mut io = toml::map::Map::new();
    if let [only] = drivers
        && only.enabled
    {
        io.insert("driver".into(), toml::Value::String(only.name.to_string()));
        io.insert("params".into(), only.params.clone());
    } else {
        let drivers = drivers
            .iter()
            .map(|driver| {
                let mut entry = toml::map::Map::from_iter([
                    ("name".into(), toml::Value::String(driver.name.to_string())),
                    ("params".into(), driver.params.clone()),
                ]);
                if !driver.enabled {
                    entry.insert("enabled".into(), toml::Value::Boolean(false));
                }
                toml::Value::Table(entry)
            })
            .collect::<Vec<_>>();
        io.insert("drivers".into(), toml::Value::Array(drivers));
    }
    if !safe_state.is_empty() {
        let entries = safe_state
            .iter()
            .map(|(address, value)| {
                toml::Value::Table(toml::map::Map::from_iter([
                    ("address".into(), toml::Value::String(address.clone())),
                    ("value".into(), toml::Value::String(value.clone())),
                ]))
            })
            .collect::<Vec<_>>();
        io.insert("safe_state".into(), toml::Value::Array(entries));
    }
    root.insert("io".into(), toml::Value::Table(io));
    toml::to_string(&toml::Value::Table(root)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The template that setup, the web setup and the wizard write names no control endpoint and
    /// no token, so every platform uses its default and no project commits a token (spec 11,
    /// section 6.8.0a).
    #[test]
    fn the_runtime_template_names_no_control_endpoint_or_token() {
        let text = render_runtime_toml(&SmolStr::new("Line_A"), 20);
        let value: toml::Value = toml::from_str(&text).expect("the template parses");
        let control = value["runtime"]["control"]
            .as_table()
            .expect("the template has [runtime.control]");

        assert!(!control.contains_key("endpoint"), "{text}");
        assert!(!control.contains_key("auth_token"), "{text}");
        crate::config::validate_runtime_toml_text(&text)
            .expect("the template is a valid runtime.toml");
    }

    /// A runtime that setup, the web setup or the wizard creates keeps its RETAIN values in
    /// `retain.bin`, as a new project does, so that a warm restart and a power cycle give them back
    /// (IEC 61131-3 Ed.3 §6.5.6.1; specification 11 §6.7). Catches the former `mode = "none"`,
    /// which started every device cold (K2, 29 October 2026).
    #[test]
    fn the_runtime_template_keeps_retain_values_in_a_file() {
        let text = render_runtime_toml(&SmolStr::new("Line_A"), 20);
        let value: toml::Value = toml::from_str(&text).expect("the template parses");
        let retain = &value["runtime"]["retain"];

        assert_eq!(retain["mode"].as_str(), Some("file"), "{text}");
        assert_eq!(retain["path"].as_str(), Some("retain.bin"), "{text}");
        crate::config::validate_runtime_toml_text(&text)
            .expect("the template is a valid runtime.toml");
    }
}
