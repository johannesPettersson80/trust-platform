use trust_ads_core::{
    AdsDataTypeDescriptor, ArrayDimension, IecDataType, SymbolDescriptor, SymbolFlag,
    SymbolSnapshot,
};

use super::*;

#[test]
fn apply_import_rejects_malformed_existing_toml() {
    let error = apply_symbol_import(
        Some("[[connections]\nname ="),
        SymbolImportApplyRequest {
            response: import_response("line1", "line1_", "MAIN.Temperature"),
            target: target("5.23.91.12.1.1", "192.168.10.5"),
            local: local("192.168.10.20.1.1"),
            existing_snapshots: Vec::new(),
            write_acknowledged: false,
        },
    )
    .expect_err("malformed existing config must fail before merge");

    assert!(matches!(
        error,
        SymbolImportApplyError::InvalidExistingToml(_)
    ));
}

#[test]
fn apply_import_projects_string_array_and_notify_mode() {
    let name = SymbolDescriptor::new(
        "GVL.Name",
        AdsDataTypeDescriptor::string("STRING(32)", 32),
        0x4020,
        0,
        33,
    )
    .with_flag(SymbolFlag::Read);
    let samples_type =
        AdsDataTypeDescriptor::scalar("DINT", IecDataType::Dint).with_dimensions(vec![
            ArrayDimension {
                lower: -2,
                upper: 2,
            },
        ]);
    let samples = SymbolDescriptor::new("GVL.Samples", samples_type, 0x4020, 40, 20)
        .with_flag(SymbolFlag::Read);
    let mut response = build_symbol_import_response(
        &SymbolImportRequest {
            connection_name: "line1".to_string(),
            symbols: Vec::new(),
            include_patterns: Vec::new(),
            name_prefix: Some("line1_".to_string()),
        },
        vec![name, samples],
    );
    response
        .candidates
        .iter_mut()
        .find(|candidate| candidate.descriptor.name == "GVL.Samples")
        .expect("samples candidate")
        .mode = UpdateMode::Notify;

    let artifacts = apply_symbol_import(
        None,
        SymbolImportApplyRequest {
            response,
            target: target("5.23.91.12.1.1", "192.168.10.5"),
            local: local("192.168.10.20.1.1"),
            existing_snapshots: Vec::new(),
            write_acknowledged: false,
        },
    )
    .expect("string and array projection");
    let config = parse_ads_toml(&artifacts.ads_toml).expect("parse generated ads.toml");
    let name = config.connections[0]
        .points
        .iter()
        .find(|point| point.point_name == "line1_gvl_name")
        .expect("name point");
    assert_eq!(name.data_type.iec_type, IecDataType::String);
    assert_eq!(name.data_type.string_len, Some(32));
    let samples = config.connections[0]
        .points
        .iter()
        .find(|point| point.point_name == "line1_gvl_samples")
        .expect("samples point");
    assert_eq!(samples.data_type.iec_type, IecDataType::Dint);
    assert_eq!(samples.data_type.dimensions.len(), 1);
    assert_eq!(samples.data_type.dimensions[0].lower, -2);
    assert_eq!(samples.data_type.dimensions[0].upper, 2);
    assert_eq!(samples.mode, UpdateMode::Notify);
}

#[test]
fn iec_type_name_covers_all_supported_scalar_types() {
    let cases = [
        (IecDataType::Bool, "BOOL"),
        (IecDataType::Sint, "SINT"),
        (IecDataType::Int, "INT"),
        (IecDataType::Dint, "DINT"),
        (IecDataType::Lint, "LINT"),
        (IecDataType::Usint, "USINT"),
        (IecDataType::Uint, "UINT"),
        (IecDataType::Udint, "UDINT"),
        (IecDataType::Ulint, "ULINT"),
        (IecDataType::Real, "REAL"),
        (IecDataType::Lreal, "LREAL"),
        (IecDataType::Byte, "BYTE"),
        (IecDataType::Word, "WORD"),
        (IecDataType::Dword, "DWORD"),
        (IecDataType::Lword, "LWORD"),
        (IecDataType::String, "STRING"),
    ];

    for (iec_type, expected) in cases {
        let descriptor = AdsDataTypeDescriptor::scalar(expected, iec_type);
        assert_eq!(iec_type_name(&descriptor), expected);
    }
}

/// An import that changes nothing leaves a commented `ads.toml` as it is written (specification
/// 11, ADS symbol-import apply and merge). Catches the import writing the whole file again from its
/// values, which drops the file's line and every comment, as it did before G587 C2b.
#[test]
fn a_reimported_connection_leaves_the_files_lines_and_comments() {
    let (stored, snapshots) = commented_two_lines();
    let again = apply_symbol_import(
        Some(&stored),
        line("line1", "5.23.91.12.1.1", "192.168.10.5", snapshots),
    )
    .expect("line1 again");
    assert_eq!(again.ads_toml, stored);
}

/// A connection that the file does not hold goes after its last connection, as a new file would
/// hold it alone, and the stored connections and comments stay as written. Catches the import
/// sorting the connections by name, which would put `line0` first.
#[test]
fn a_new_connection_goes_after_the_last_and_is_not_sorted_in() {
    let (stored, snapshots) = commented_two_lines();
    let added = apply_symbol_import(
        Some(&stored),
        line("line0", "5.23.91.12.1.3", "192.168.10.7", snapshots),
    )
    .expect("line0");
    let alone = apply_symbol_import(
        None,
        line("line0", "5.23.91.12.1.3", "192.168.10.7", Vec::new()),
    )
    .expect("line0 alone");
    assert_eq!(added.ads_toml, format!("{stored}\n{}", alone.ads_toml));
}

/// A connection as an engineer finished it by hand: a name of their own, a value that the program
/// writes, a point given by its address, encryption, and no port.
const FINISHED: &str = "[[connections]]\nname = \"line1\"\ntarget_net_id = \"5.23.91.12.1.1\"\n\
    host = \"192.168.10.5\"\nlocal_net_id = \"10.0.0.9.1.1\"\ntransport = \"secure\"\n\
    auto_add_route = false\n\n\
    # The oven's setpoint.\n[[connections.points]]\nvar = \"Oven_Setpoint\"\n\
    symbol = \"MAIN.Setpoint\"\ntype = \"REAL\"\naccess = \"read_write\"\nmode = \"notify\"\n\
    allow_retain_read = true\n\n\
    [[connections.points]]\nvar = \"Counter\"\nindex_group = 16416\nindex_offset = 8\nsize = 4\n\
    type = \"DINT\"\naccess = \"read\"\n\n\
    [[connections.points]]\nvar = \"Old\"\nsymbol = \"MAIN.Old\"\ntype = \"REAL\"\n";

/// The import of `symbols` into `line1` of [`FINISHED`], each selected.
fn into_finished(symbols: &[&str]) -> SymbolImportApplyRequest {
    SymbolImportApplyRequest {
        response: build_symbol_import_response(
            &SymbolImportRequest {
                connection_name: "line1".to_string(),
                symbols: Vec::new(),
                include_patterns: Vec::new(),
                name_prefix: Some("line1_".to_string()),
            },
            symbols
                .iter()
                .map(|symbol| real_symbol(symbol).with_flag(SymbolFlag::Write))
                .collect(),
        ),
        target: target("5.23.91.12.1.1", "192.168.10.5"),
        local: local("192.168.10.20.1.1"),
        existing_snapshots: Vec::new(),
        write_acknowledged: false,
    }
}

/// One more symbol keeps the points that the project has, whole, and removes the one that is no
/// longer selected (specification 11, ADS symbol-import apply and merge). Catches the import
/// building every point anew, which renames the variables that the program uses, sets their access
/// and mode back, and drops a point given by its address.
#[test]
fn one_more_symbol_keeps_the_points_that_the_project_has() {
    let artifacts = apply_symbol_import(
        Some(FINISHED),
        into_finished(&["MAIN.Setpoint", "MAIN.Temperature"]),
    )
    .expect("one more symbol");
    let end_of_kept = FINISHED
        .find("[[connections.points]]\nvar = \"Old\"")
        .expect("Old");
    let added = "[[connections.points]]\nvar = \"line1_main_temperature\"\n\
        symbol = \"MAIN.Temperature\"\ntype = \"REAL\"\naccess = \"read\"\nmode = \"poll\"\n";
    assert_eq!(
        artifacts.ads_toml,
        format!("{}{added}", &FINISHED[..end_of_kept])
    );
}

/// The import keeps the connection's settings (specification 11, ADS symbol-import apply and
/// merge). Catches `transport = "plain"` and `insecure_transport = true` written over a secured
/// connection.
#[test]
fn an_import_never_takes_the_encryption_of_a_connection_away() {
    let artifacts = apply_symbol_import(Some(FINISHED), into_finished(&["MAIN.Temperature"]))
        .expect("an import");
    let settings =
        |text: &str| text[..text.find("[[connections.points]]").expect("a point")].to_owned();
    let kept = settings(&artifacts.ads_toml);
    assert!(kept.contains("transport = \"secure\""), "{kept}");
    assert!(kept.contains("local_net_id = \"10.0.0.9.1.1\""), "{kept}");
    assert!(!kept.contains("insecure_transport"), "{kept}");
    assert!(!kept.contains("ams_port"), "{kept}");
}

/// A symbol that the project writes already needs no new acknowledgement (specification 11, ADS
/// symbol-import apply and merge): only a new point asks for it. Catches both an import that is
/// refused for the points chosen before and one that lets a new write through.
#[test]
fn only_a_new_write_asks_for_the_acknowledgement() {
    let request = |symbol: &str| {
        let mut request = into_finished(&[symbol]);
        request.response.candidates[0].access = PointAccess::ReadWrite;
        request
    };
    let kept = apply_symbol_import(Some(FINISHED), request("MAIN.Setpoint")).expect("kept");
    assert!(kept.ads_toml.contains("var = \"Oven_Setpoint\""));
    assert!(matches!(
        apply_symbol_import(Some(FINISHED), request("MAIN.Temperature")),
        Err(SymbolImportApplyError::WriteBindingRequiresAcknowledgement { .. })
    ));
}

/// The import of `MAIN.Temperature` of the PLC at `ip` with the AMS Net ID `net_id` as the
/// connection `connection`, whose point's name begins with `<connection>_`.
fn line(
    connection: &str,
    net_id: &str,
    ip: &str,
    existing_snapshots: Vec<SymbolSnapshot>,
) -> SymbolImportApplyRequest {
    SymbolImportApplyRequest {
        response: import_response(connection, &format!("{connection}_"), "MAIN.Temperature"),
        target: target(net_id, ip),
        local: local("192.168.10.20.1.1"),
        existing_snapshots,
        write_acknowledged: false,
    }
}

/// The `ads.toml` that imports of `line1` and then `line2` write, with a line for the file and
/// comments above the first connection and above the second connection's point, and the cached
/// snapshots of both.
fn commented_two_lines() -> (String, Vec<SymbolSnapshot>) {
    let first = apply_symbol_import(
        None,
        line("line1", "5.23.91.12.1.1", "192.168.10.5", Vec::new()),
    )
    .expect("line1");
    let both = apply_symbol_import(
        Some(&first.ads_toml),
        line("line2", "5.23.91.12.1.2", "192.168.10.6", first.snapshots),
    )
    .expect("line2");
    let mut text = both.ads_toml;
    let line2_point = text.rfind("[[connections.points]]").expect("line2's point");
    text.insert_str(line2_point, "# The capping line's temperature\n");
    let stored = format!(
        "## ads.toml: the TwinCAT runtimes that this runtime reads and writes.\n\n\
         # The filling line's PLC\n{text}"
    );
    (stored, both.snapshots)
}

fn import_response(connection: &str, prefix: &str, symbol: &str) -> SymbolImportResponse {
    build_symbol_import_response(
        &SymbolImportRequest {
            connection_name: connection.to_string(),
            symbols: Vec::new(),
            include_patterns: Vec::new(),
            name_prefix: Some(prefix.to_string()),
        },
        vec![real_symbol(symbol)],
    )
}

fn real_symbol(name: &str) -> SymbolDescriptor {
    SymbolDescriptor::new(
        name,
        AdsDataTypeDescriptor::scalar("REAL", IecDataType::Real),
        0x4020,
        0,
        4,
    )
    .with_flag(SymbolFlag::Read)
}

fn target(net_id: &str, ip: &str) -> TargetIdentity {
    TargetIdentity {
        os_version: None,
        fingerprint: None,
        name: Some("CX".to_string()),
        ip: ip.to_string(),
        ams_net_id: net_id.to_string(),
        ams_port: 851,
        tc_version: Some("3.1.4024".to_string()),
    }
}

fn local(net_id: &str) -> LocalIdentity {
    LocalIdentity {
        host_name: Some("line-controller".to_string()),
        chosen_ip: "192.168.10.20".to_string(),
        ams_net_id: net_id.to_string(),
        nic: Some("eth0".to_string()),
        candidates: Vec::new(),
        classification: crate::ads::diagnostics::LocalNetworkClassification::Lan,
    }
}
