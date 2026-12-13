use super::*;
use crate::debug::DebugSnapshot;
use crate::memory::VariableStorage;
use crate::value::{ArrayValue, Duration as PlcDuration, EnumValue, StructValue, Value};
use crate::CompiledVariable;

fn temp_path(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    trust_test_support::unique_temp_path(&format!("trust-historian-{name}-{stamp}.jsonl"))
}

fn snapshot_with_values(counter: i16, temp: f64, active: bool) -> DebugSnapshot {
    let mut storage = VariableStorage::default();
    storage.set_global("Counter", Value::Int(counter));
    storage.set_global("Temp", Value::LReal(temp));
    storage.set_global("Active", Value::Bool(active));
    storage.set_global("Label", Value::String(SmolStr::new("Pump-A")));
    DebugSnapshot {
        storage,
        now: PlcDuration::from_millis(1_000),
        compiled: None,
    }
}

fn basic_config(path: PathBuf) -> HistorianConfig {
    HistorianConfig {
        enabled: true,
        sample_interval_ms: 100,
        mode: RecordingMode::All,
        include: Vec::new(),
        history_path: path,
        max_entries: 1_000,
        prometheus_enabled: true,
        prometheus_path: SmolStr::new("/metrics"),
        alerts: Vec::new(),
    }
}

#[test]
fn recording_fidelity_and_sample_interval_are_enforced() {
    let path = temp_path("fidelity");
    let service = HistorianService::new(basic_config(path.clone()), None).expect("service");
    let first = snapshot_with_values(7, 21.5, true);
    let second = snapshot_with_values(8, 25.0, false);

    let captured = service
        .capture_snapshot_at(&first, 1_000)
        .expect("capture first");
    assert!(captured >= 4);
    let skipped = service
        .capture_snapshot_at(&first, 1_050)
        .expect("capture skipped");
    assert_eq!(skipped, 0, "sample interval should suppress early capture");
    let captured_again = service
        .capture_snapshot_at(&second, 1_150)
        .expect("capture second");
    assert!(captured_again >= 4);

    let counter = service.query(Some("Counter"), None, 10);
    assert_eq!(counter.len(), 2);
    assert_eq!(counter[0].value, HistorianValue::Integer(7));
    assert_eq!(counter[1].value, HistorianValue::Integer(8));

    let active = service.query(Some("Active"), None, 10);
    assert_eq!(active[0].value, HistorianValue::Bool(true));
    assert_eq!(active[1].value, HistorianValue::Bool(false));

    let label = service.query(Some("Label"), None, 10);
    assert_eq!(label[0].value, HistorianValue::String("Pump-A".to_string()));

    let _ = std::fs::remove_file(path);
}

#[test]
fn persistent_backend_reloads_across_service_restart() {
    let path = temp_path("durability");
    {
        let service = HistorianService::new(basic_config(path.clone()), None).expect("service");
        let snapshot = snapshot_with_values(42, 10.0, true);
        service
            .capture_snapshot_at(&snapshot, 2_000)
            .expect("capture");
    }
    let restarted = HistorianService::new(basic_config(path.clone()), None).expect("restart");
    let counter = restarted.query(Some("Counter"), None, 10);
    assert_eq!(counter.len(), 1);
    assert_eq!(counter[0].value, HistorianValue::Integer(42));

    let _ = std::fs::remove_file(path);
}

#[test]
fn alert_threshold_debounce_and_file_hook_contract() {
    let history_path = temp_path("alerts-history");
    let hook_path = temp_path("alerts-hook");
    let mut config = basic_config(history_path.clone());
    config.sample_interval_ms = 1;
    config.alerts = vec![AlertRule {
        name: SmolStr::new("high_temp"),
        variable: SmolStr::new("Temp"),
        above: Some(50.0),
        below: None,
        debounce_samples: 2,
        hook: Some(SmolStr::new(hook_path.to_string_lossy())),
    }];

    let service = HistorianService::new(config, None).expect("service");

    service
        .capture_snapshot_at(&snapshot_with_values(1, 40.0, true), 1_000)
        .expect("below threshold");
    service
        .capture_snapshot_at(&snapshot_with_values(1, 60.0, true), 1_010)
        .expect("first breach");
    service
        .capture_snapshot_at(&snapshot_with_values(1, 61.0, true), 1_020)
        .expect("second breach");
    service
        .capture_snapshot_at(&snapshot_with_values(1, 45.0, true), 1_030)
        .expect("clear");

    let events = service.alerts(10);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].state, AlertState::Triggered);
    assert_eq!(events[1].state, AlertState::Cleared);

    let hook_lines = std::fs::read_to_string(&hook_path).expect("hook file");
    let hook_count = hook_lines.lines().count();
    assert_eq!(hook_count, 2);

    let _ = std::fs::remove_file(history_path);
    let _ = std::fs::remove_file(hook_path);
}

#[test]
fn allowlist_mode_records_matching_paths_only() {
    let path = temp_path("allowlist");
    let mut config = basic_config(path.clone());
    config.mode = RecordingMode::Allowlist;
    config.include = vec![SmolStr::new("Temp"), SmolStr::new("retain.*")];
    let service = HistorianService::new(config, None).expect("service");

    let mut storage = VariableStorage::default();
    storage.set_global("Counter", Value::Int(9));
    storage.set_global("Temp", Value::LReal(5.0));
    storage.set_retain("Persist", Value::Bool(true));
    let snapshot = DebugSnapshot {
        storage,
        now: PlcDuration::from_millis(500),
        compiled: None,
    };
    service
        .capture_snapshot_at(&snapshot, 3_000)
        .expect("capture");

    assert_eq!(service.query(Some("Counter"), None, 10).len(), 0);
    assert_eq!(service.query(Some("Temp"), None, 10).len(), 1);
    assert_eq!(service.query(Some("retain.Persist"), None, 10).len(), 1);

    let _ = std::fs::remove_file(path);
}

#[test]
fn prometheus_render_includes_runtime_and_historian_metrics() {
    let runtime = RuntimeMetricsSnapshot {
        uptime_ms: 1200,
        faults: 1,
        overruns: 2,
        ..RuntimeMetricsSnapshot::default()
    };
    let body = render_prometheus(
        &runtime,
        Some(HistorianPrometheusSnapshot {
            samples_total: 10,
            series_total: 3,
            alerts_total: 4,
        }),
    );
    assert!(body.contains("trust_runtime_uptime_ms 1200"));
    assert!(body.contains("trust_runtime_faults_total 1"));
    assert!(body.contains("trust_runtime_historian_samples_total 10"));
    assert!(body.contains("trust_runtime_historian_alerts_total 4"));
}

/// A variable of the stand-in compiled program: a variable of the program instance its qualified
/// `name` names, else a global.
fn compiled_variable(symbol: u32, name: &str, type_name: &str) -> CompiledVariable {
    let (program, member) = match name.split_once('.') {
        Some((program, member)) => (Some(SmolStr::new(program)), member),
        None => (None, name),
    };
    CompiledVariable {
        symbol,
        name: SmolStr::new(name),
        program,
        member: SmolStr::new(member),
        type_name: SmolStr::new(type_name),
        retained: false,
        constant: false,
        instance: false,
        hidden: false,
    }
}

/// `PROGRAM Vat` with `RegState : INT := 1;`, `Count : DINT := 7;` (RETAIN),
/// `Recipe : RECIPE := (Temp := 72.5, Steps := [3, 4]);` and `Timer : TON;` whose `Q` is TRUE, and
/// the globals `Speed : INT := 5;` and `Persist : BOOL := TRUE;` (RETAIN), in the order of
/// `CompiledState::variables`: the program instance's own variables, then the globals.
fn compiled_vat() -> Vec<CompiledVariable> {
    vec![
        compiled_variable(0, "Vat.RegState", "INT"),
        CompiledVariable {
            retained: true,
            ..compiled_variable(1, "Vat.Count", "DINT")
        },
        compiled_variable(2, "Vat.Recipe", "RECIPE"),
        CompiledVariable {
            instance: true,
            ..compiled_variable(3, "Vat.Timer", "TON")
        },
        compiled_variable(4, "Speed", "INT"),
        CompiledVariable {
            retained: true,
            ..compiled_variable(5, "Persist", "BOOL")
        },
    ]
}

/// The values of the stand-in state by symbol. It answers for the instance too, so that only its
/// flag leaves it out.
fn compiled_vat_value(symbol: u32) -> Option<Value> {
    match symbol {
        0 => Some(Value::Int(1)),
        1 => Some(Value::DInt(7)),
        2 => {
            // TYPE RECIPE : STRUCT Temp : LREAL; Steps : ARRAY [1..2] OF INT; END_STRUCT END_TYPE
            let steps = Value::Array(Box::new(ArrayValue::from_canonical_parts(
                vec![Value::Int(3), Value::Int(4)],
                vec![(1, 2)],
            )));
            let fields = [
                (SmolStr::new("Temp"), Value::LReal(72.5)),
                (SmolStr::new("Steps"), steps),
            ];
            Some(Value::Struct(Arc::new(StructValue::from_untyped_parts(
                SmolStr::new("RECIPE"),
                fields.into_iter().collect(),
            ))))
        }
        3 => Some(Value::Bool(true)),
        4 => Some(Value::Int(5)),
        5 => Some(Value::Bool(true)),
        6 => Some(Value::Bool(true)),
        _ => None,
    }
}

/// The members of the stand-in state's instances by symbol: the timer's `Q`.
fn compiled_vat_members(symbol: u32) -> Vec<CompiledVariable> {
    match symbol {
        3 => vec![CompiledVariable {
            program: None,
            member: SmolStr::new("Q"),
            ..compiled_variable(6, "Vat.Timer.Q", "BOOL")
        }],
        _ => Vec::new(),
    }
}

/// A compiled program's storage is empty, so its samples come from its variables, under the paths
/// an interpreted program's samples take: the program instance's variables and the globals by
/// their declared full names, a structure's members and an array's elements (`.Temp`, and `[1]` for
/// the first element of `Steps : ARRAY [1..2] OF INT`, its declared subscript), an instance by its
/// members (`Vat.Timer.Q`), and retained variables by their
/// names only, as an interpreted program has no retain bank either; every sample is stamped with
/// the scan's logical time. Catches a compiled program that records nothing, an instance recorded
/// by a value or not at all, a `retain.` copy an interpreted program does not record, and a sample
/// stamped with another time.
#[test]
fn a_compiled_program_records_the_samples_of_an_interpreted_one() {
    let samples = compiled_samples(
        &compiled_vat(),
        &compiled_vat_value,
        &compiled_vat_members,
        PlcDuration::from_millis(250),
        &basic_config(PathBuf::new()),
        &[],
        4_000,
    );
    let recorded: Vec<_> = samples
        .iter()
        .map(|sample| (sample.variable.as_str(), sample.value.clone()))
        .collect();
    assert_eq!(
        recorded,
        vec![
            ("Vat.RegState", HistorianValue::Integer(1)),
            ("Vat.Count", HistorianValue::Integer(7)),
            ("Vat.Recipe.Temp", HistorianValue::Float(72.5)),
            ("Vat.Recipe.Steps[1]", HistorianValue::Integer(3)),
            ("Vat.Recipe.Steps[2]", HistorianValue::Integer(4)),
            ("Vat.Timer.Q", HistorianValue::Bool(true)),
            ("Speed", HistorianValue::Integer(5)),
            ("Persist", HistorianValue::Bool(true)),
        ]
    );
    assert!(samples
        .iter()
        .all(|sample| sample.timestamp_ms == 4_000 && sample.source_time_ns == 250_000_000));
}

/// Specification 11, "Runtime historian recording and export contract": an array's elements are
/// named by their declared subscripts, separated by commas, the rightmost changing fastest (IEC
/// 61131-3 Ed.3 §6.4.4.5): `Offsets : ARRAY[-1..0] OF INT` holding 7 and 8 gives `Offsets[-1]` = 7
/// and `Offsets[0]` = 8, and `Grid : ARRAY[0..1, 1..2] OF INT` holding 1, 2, 3, 4 gives
/// `Grid[0,1]` = 1, `Grid[0,2]` = 2, `Grid[1,1]` = 3 and `Grid[1,2]` = 4. Catches elements numbered
/// from 0 whatever their bounds, the leftmost subscript changing fastest, and subscripts written
/// otherwise than Structured Text writes them.
#[test]
fn an_arrays_elements_are_named_by_their_declared_subscripts() {
    let array = |elements: &[i16], dimensions: Vec<(i64, i64)>| {
        Value::Array(Box::new(ArrayValue::from_canonical_parts(
            elements.iter().copied().map(Value::Int).collect(),
            dimensions,
        )))
    };
    let config = basic_config(PathBuf::new());
    let mut recorded = Vec::new();
    let offsets = array(&[7, 8], vec![(-1, 0)]);
    flatten_value("Offsets", &offsets, None, &config, &[], &mut recorded);
    let grid = array(&[1, 2, 3, 4], vec![(0, 1), (1, 2)]);
    flatten_value("Grid", &grid, None, &config, &[], &mut recorded);
    let recorded: Vec<_> = recorded
        .iter()
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    assert_eq!(
        recorded,
        vec![
            ("Offsets[-1]", HistorianValue::Integer(7)),
            ("Offsets[0]", HistorianValue::Integer(8)),
            ("Grid[0,1]", HistorianValue::Integer(1)),
            ("Grid[0,2]", HistorianValue::Integer(2)),
            ("Grid[1,1]", HistorianValue::Integer(3)),
            ("Grid[1,2]", HistorianValue::Integer(4)),
        ]
    );
}

/// Specification 11: an `include` entry records the name that it equals, so `Vat.Recipe.Steps[2]`
/// records the second element of `Steps : ARRAY [1..2] OF INT`, 4, and nothing else, though as a
/// glob pattern its `[2]` matches only the character `2`. Catches an element that an allowlist
/// cannot name.
#[test]
fn an_include_entry_records_the_element_that_it_names() {
    let mut config = basic_config(PathBuf::new());
    config.mode = RecordingMode::Allowlist;
    config.include = vec![SmolStr::new("Vat.Recipe.Steps[2]")];
    let patterns = compile_patterns(&config.include).expect("patterns");
    let samples = compiled_samples(
        &compiled_vat(),
        &compiled_vat_value,
        &compiled_vat_members,
        PlcDuration::from_millis(250),
        &config,
        &patterns,
        4_000,
    );
    let recorded: Vec<_> = samples
        .iter()
        .map(|sample| (sample.variable.as_str(), sample.value.clone()))
        .collect();
    assert_eq!(
        recorded,
        vec![("Vat.Recipe.Steps[2]", HistorianValue::Integer(4))]
    );
}

/// In allowlist mode a compiled program records the paths the configured names match, as an
/// interpreted program does, and nothing else: `Speed` and `Vat.Timer.*` give `Speed` and
/// `Vat.Timer.Q`. Catches an allowlist that a compiled program ignores.
#[test]
fn allowlist_mode_records_matching_paths_of_a_compiled_program_only() {
    let mut config = basic_config(PathBuf::new());
    config.mode = RecordingMode::Allowlist;
    config.include = vec![SmolStr::new("Speed"), SmolStr::new("Vat.Timer.*")];
    let patterns = compile_patterns(&config.include).expect("patterns");
    let samples = compiled_samples(
        &compiled_vat(),
        &compiled_vat_value,
        &compiled_vat_members,
        PlcDuration::from_millis(250),
        &config,
        &patterns,
        4_000,
    );
    let recorded: Vec<_> = samples
        .iter()
        .map(|sample| sample.variable.as_str())
        .collect();
    assert_eq!(recorded, vec!["Vat.Timer.Q", "Speed"]);
}

/// The names that the historian records of a compiled program in `all` mode, in the order that it
/// records them, are its samples' names (specification 11): the program instance's variables, a
/// structure's members and an array's elements, an instance's members, and the globals. Catches a
/// name listed that the historian does not record, such as the instance `Vat.Timer` itself, and
/// one left out.
#[test]
fn the_recordable_names_are_the_names_of_the_samples_in_all_mode() {
    assert_eq!(
        recordable_names(&compiled_vat(), &compiled_vat_value, &compiled_vat_members),
        vec![
            "Vat.RegState",
            "Vat.Count",
            "Vat.Recipe.Temp",
            "Vat.Recipe.Steps[1]",
            "Vat.Recipe.Steps[2]",
            "Vat.Timer.Q",
            "Speed",
            "Persist",
        ]
    );
}

/// Specification 11: an `include` entry records each name that it equals or matches as a glob
/// pattern, letter case counting. Of the stand-in program's names, `Vat.Recipe.Steps[2]` records
/// that element, `Vat.Recipe.*` the structure's three values and `vat.*` none; `Vat.[` is no glob
/// pattern, which the runtime refuses. Catches an entry compared otherwise than the historian
/// compares it as it records: an element that an entry names left out, or case ignored.
#[test]
fn an_include_entry_records_the_names_that_it_equals_or_matches() {
    let names = recordable_names(&compiled_vat(), &compiled_vat_value, &compiled_vat_members);
    let included = |entry: &str| {
        included_names(entry, &names)
            .map(|found| found.into_iter().cloned().collect::<Vec<String>>())
    };
    assert_eq!(
        included("Vat.Recipe.Steps[2]").ok(),
        Some(vec!["Vat.Recipe.Steps[2]".to_owned()])
    );
    assert_eq!(
        included("Vat.Recipe.*").ok(),
        Some(vec![
            "Vat.Recipe.Temp".to_owned(),
            "Vat.Recipe.Steps[1]".to_owned(),
            "Vat.Recipe.Steps[2]".to_owned(),
        ])
    );
    assert_eq!(included("vat.*").ok(), Some(Vec::new()));
    assert!(included("Vat.[").is_err());
}

/// `mode` names `all` or `allowlist` (specification 11, the runtime.toml reference), read in any
/// letter case and without the spaces around it, as the file's check has always read it, and no
/// other text names a mode. Catches a mode read otherwise than the file's check reads it.
#[test]
fn the_mode_names_all_or_allowlist() {
    assert_eq!(RecordingMode::named("all"), Some(RecordingMode::All));
    assert_eq!(
        RecordingMode::named("allowlist"),
        Some(RecordingMode::Allowlist)
    );
    assert_eq!(
        RecordingMode::named(" AllowList "),
        Some(RecordingMode::Allowlist)
    );
    assert_eq!(RecordingMode::named("every"), None);
}

/// Specification 11: an alert compares the value of a sample as a number, and the historian
/// records a string, a character and an enumeration's value as text, which no alert compares.
/// Of the stand-in program `Label : STRING`, `Mode : (Idle, Run)`, `Level : REAL`,
/// `Elapsed : TIME`, `Running : BOOL` and `Code : CHAR`, an alert compares `Level`, `Elapsed`
/// (as its milliseconds) and `Running` (as 0 or 1), and not `Label`, `Mode` or `Code`. Catches
/// an alert's `variable` that names text told as compared, and a time or a BOOL told as not.
#[test]
fn an_alert_compares_the_values_that_the_historian_records_as_numbers() {
    let variables: Vec<CompiledVariable> = ["Label", "Mode", "Level", "Elapsed", "Running", "Code"]
        .into_iter()
        .zip(0..)
        .map(|(name, symbol)| compiled_variable(symbol, name, ""))
        .collect();
    let value_of = |symbol: u32| match symbol {
        0 => Some(Value::String(SmolStr::new("Batch 7"))),
        1 => Some(Value::Enum(Box::new(EnumValue::from_canonical_parts(
            SmolStr::new("STATE"),
            SmolStr::new("Idle"),
            0,
        )))),
        2 => Some(Value::Real(1.5)),
        3 => Some(Value::Time(PlcDuration::from_millis(250))),
        4 => Some(Value::Bool(true)),
        5 => Some(Value::Char(b'A')),
        _ => None,
    };
    assert_eq!(
        recordable_values(&variables, &value_of, &|_| Vec::new()),
        [
            ("Label", false),
            ("Mode", false),
            ("Level", true),
            ("Elapsed", true),
            ("Running", true),
            ("Code", false),
        ]
        .map(|(name, compared)| (name.to_owned(), compared))
    );
}

/// Specification 11, 6.9.6: an alert's webhook offers the hybrid post-quantum key exchange
/// X25519MLKEM768 first, then X25519, secp256r1 and secp384r1; the webhook goes to a listener that
/// records its ClientHello. Catches a webhook posted with ureq's own TLS settings, which take
/// rustls's ring provider in a process that installed none, and so offer X25519, secp256r1 and
/// secp384r1 only.
#[test]
fn an_alert_webhook_offers_the_hybrid_post_quantum_key_exchange_first() {
    use crate::security::client_hello_recorder::{ClientHelloRecorder, OFFERED_GROUPS};

    let recorder = ClientHelloRecorder::start();
    let webhook = HookTarget::Webhook(SmolStr::new(format!(
        "https://{}/alerts",
        recorder.address()
    )));
    let event = HistorianAlertEvent {
        timestamp_ms: 1,
        rule: String::from("level-high"),
        variable: String::from("Main.Level"),
        state: AlertState::Triggered,
        value: Some(9.5),
        threshold: String::from("above 9"),
    };
    dispatch_hook(&webhook, &event);
    assert_eq!(recorder.offered(), OFFERED_GROUPS);
}
