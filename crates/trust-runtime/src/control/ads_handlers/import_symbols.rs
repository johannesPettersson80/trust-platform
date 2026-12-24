use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use trust_ads_core::{PointAccess, SymbolFlag, SymbolSnapshot};

use crate::ads::diagnostics::{
    CredentialChannelClassification, LocalIdentity, RoutePlan, TargetIdentity,
};
use crate::ads::onboarding::{
    apply_symbol_import, build_route_plan, build_symbol_import_response,
    upload_failure_implies_missing_return_route, OnboardingWireError, RoutePlanRequest,
    RoutePlanRole, SymbolImportApplyRequest, SymbolImportRequest,
};
use crate::bundle_builder::device_variables::{settle, ProjectNames};

use super::super::{ControlResponse, ControlState};

mod artifacts;

use artifacts::{
    display_path, preflight_generated_output, read_optional_project_file, ImportArtifactPaths,
};

pub(in crate::control) fn handle_ads_import_symbols(
    id: u64,
    params: Option<serde_json::Value>,
    _state: &ControlState,
) -> ControlResponse {
    let params: ImportSymbolsControlParams = match params {
        Some(value) => match serde_json::from_value(value) {
            Ok(parsed) => parsed,
            Err(error) => return ControlResponse::error(id, format!("invalid params: {error}")),
        },
        None => return ControlResponse::error(id, "missing params".into()),
    };

    let request = SymbolImportRequest {
        connection_name: params.connection_name.clone(),
        symbols: params.symbols.clone(),
        include_patterns: params.include_patterns,
        name_prefix: params.name_prefix,
    };
    let symbols = if let Some(mut snapshot) = params.snapshot {
        snapshot.canonicalize();
        if snapshot.route_name != request.connection_name {
            return ControlResponse::error(
                id,
                format!(
                    "snapshot route '{}' does not match import connection '{}'",
                    snapshot.route_name, request.connection_name
                ),
            );
        }
        snapshot.symbols
    } else {
        let Some(target) = params.target else {
            return ControlResponse::error(
                id,
                "ads.import_symbols requires either a cached snapshot or a live target".to_string(),
            );
        };
        match upload_live_symbols(&target) {
            Ok(symbols) => symbols,
            Err(error) => return ControlResponse::error(id, error.to_string()),
        }
    };

    let response = build_symbol_import_response(&request, symbols);
    match serde_json::to_value(response) {
        Ok(value) => ControlResponse::ok(id, value),
        Err(error) => ControlResponse::error(
            id,
            format!("ADS import-symbols serialization failed: {error}"),
        ),
    }
}

pub(in crate::control) fn handle_ads_import_symbols_apply(
    id: u64,
    params: Option<serde_json::Value>,
    state: &ControlState,
) -> ControlResponse {
    let Some(params) = params else {
        return ControlResponse::error(id, "missing params".into());
    };
    let Some(project_root) = state.project_root.as_ref() else {
        return ControlResponse::error(
            id,
            "ads.import_symbols.apply requires a runtime project_root".to_string(),
        );
    };
    match import_symbols_from_params(project_root, params) {
        Ok(value) => ControlResponse::ok(id, value),
        Err(error) => ControlResponse::error(id, error),
    }
}

/// Import the selected ADS symbols into a project's `ads.toml`, snapshot cache and generated ST.
///
/// The same function backs the `ads.import_symbols.apply` control request and the offline import
/// of the panel's `ads.tags_set` (design §4.3 B7; specification 25 §5.4).
pub(crate) fn import_symbols_from_params(
    project_root: &Path,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let params: ImportSymbolsApplyControlParams =
        serde_json::from_value(params).map_err(|error| format!("invalid params: {error}"))?;
    let report = apply_import_to_project(project_root, params)?;
    serde_json::to_value(report)
        .map_err(|error| format!("ADS import-symbols apply serialization failed: {error}"))
}

#[cfg(feature = "ads-wire")]
fn upload_live_symbols(
    target: &TargetIdentity,
) -> Result<Vec<trust_ads_core::SymbolDescriptor>, OnboardingWireError> {
    let mut wire = crate::ads::onboarding::AdsRsOnboardingWire::default();
    crate::ads::onboarding::AdsOnboardingWire::upload_symbols(&mut wire, target)
}

#[cfg(not(feature = "ads-wire"))]
fn upload_live_symbols(
    _target: &TargetIdentity,
) -> Result<Vec<trust_ads_core::SymbolDescriptor>, OnboardingWireError> {
    Err(OnboardingWireError::new(
        crate::ads::onboarding::OnboardingWireErrorKind::UnsupportedOperation,
        "ADS live symbol import needs an ads-wire build or a cached snapshot",
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportSymbolsControlParams {
    connection_name: String,
    #[serde(default)]
    symbols: Vec<String>,
    #[serde(default)]
    include_patterns: Vec<String>,
    #[serde(default)]
    name_prefix: Option<String>,
    #[serde(default)]
    target: Option<TargetIdentity>,
    #[serde(default)]
    snapshot: Option<SymbolSnapshot>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportSymbolsApplyControlParams {
    connection_name: String,
    #[serde(default)]
    symbols: Vec<SelectedSymbol>,
    #[serde(default)]
    include_patterns: Vec<String>,
    #[serde(default)]
    name_prefix: Option<String>,
    #[serde(default)]
    target: Option<TargetIdentity>,
    #[serde(default)]
    local: Option<LocalIdentity>,
    #[serde(default)]
    credential_channel: Option<CredentialChannelClassification>,
    #[serde(default)]
    snapshot: Option<SymbolSnapshot>,
    #[serde(default)]
    write_acknowledged: bool,
    #[serde(default)]
    ads_toml_path: Option<String>,
    #[serde(default)]
    snapshot_path: Option<String>,
    #[serde(default)]
    generated_path: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum SelectedSymbol {
    Name(String),
    Object {
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        name: Option<String>,
    },
}

#[derive(Debug, Serialize)]
struct ImportSymbolsApplyReport {
    schema_version: u32,
    applied: bool,
    lifecycle_effect: &'static str,
    connection_name: String,
    selected_count: usize,
    /// The variables that the import added to the program.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    added_variables: Vec<String>,
    candidate_count: usize,
    ads_toml_path: String,
    snapshot_path: String,
    generated_path: String,
    message: String,
    /// Whether the ADS tag import changed `runtime.toml` (spec 25 §5.8).
    runtime_toml_changed: bool,
    /// Why ADS could not be enabled automatically, when `runtime.toml` is missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    runtime_toml_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    route: Option<serde_json::Value>,
}

fn apply_import_to_project(
    project_root: &Path,
    params: ImportSymbolsApplyControlParams,
) -> Result<ImportSymbolsApplyReport, String> {
    let artifact_paths = ImportArtifactPaths::resolve(project_root, &params)?;
    let target = params
        .target
        .clone()
        .ok_or_else(|| "ads.import_symbols.apply requires target identity".to_string())?;
    let local = match params.local {
        Some(local) => local,
        None => derive_local_identity_for_apply(&target)?,
    };
    let channel = params
        .credential_channel
        .unwrap_or(CredentialChannelClassification::TrustedSameHost);
    let route_plan =
        build_import_route_plan(params.connection_name.as_str(), &target, &local, channel);
    let symbols = selected_symbol_names(params.symbols)?;
    if symbols.is_empty() && params.include_patterns.is_empty() {
        return Err(
            "ads.import_symbols.apply requires symbols[] or include_patterns[] for selection"
                .to_string(),
        );
    }
    let mut snapshot = if let Some(mut snapshot) = params.snapshot {
        snapshot.canonicalize();
        if snapshot.route_name != params.connection_name {
            return Err(format!(
                "snapshot route '{}' does not match import connection '{}'",
                snapshot.route_name, params.connection_name
            ));
        }
        snapshot
    } else {
        let symbols = match upload_live_symbols(&target) {
            Ok(symbols) => symbols,
            Err(error) if upload_failure_implies_missing_return_route(&error) => {
                return Ok(route_missing_apply_report(
                    params.connection_name,
                    symbols.len(),
                    error.to_string(),
                    route_plan,
                    &artifact_paths,
                ));
            }
            Err(error) => return Err(format!("ADS symbol upload failed: {error}")),
        };
        SymbolSnapshot::new(params.connection_name.clone(), symbols)
    };
    snapshot.canonicalize();

    let request = SymbolImportRequest {
        connection_name: params.connection_name.clone(),
        symbols,
        include_patterns: params.include_patterns,
        name_prefix: params.name_prefix,
    };
    let mut response = build_symbol_import_response(&request, snapshot.symbols.clone());
    // The interface declares each variable itself, so a new one takes a name that the program has
    // not.
    let generated_name = display_path(
        artifact_paths
            .generated
            .strip_prefix(project_root)
            .unwrap_or(&artifact_paths.generated),
    );
    let names = ProjectNames::of(project_root, &generated_name);
    for candidate in response
        .candidates
        .iter_mut()
        .filter(|candidate| candidate.selected)
    {
        let readable = candidate.descriptor.flags.contains(&SymbolFlag::Read);
        let writable = candidate.descriptor.flags.contains(&SymbolFlag::Write);
        candidate.access = import_access(readable, writable, params.write_acknowledged);
        candidate.suggested_var = names.free_name(&candidate.suggested_var, None, &BTreeSet::new());
    }
    let candidate_count = response.candidates.len();
    let existing_ads_toml = read_optional_project_file(&artifact_paths.ads_toml)?;
    let existing_snapshots = load_project_snapshots(project_root)?;
    preflight_generated_output(
        &artifact_paths.generated,
        existing_ads_toml.as_deref(),
        &existing_snapshots,
    )?;
    let artifacts = apply_symbol_import(
        existing_ads_toml.as_deref(),
        SymbolImportApplyRequest {
            response,
            target,
            local,
            existing_snapshots,
            write_acknowledged: params.write_acknowledged,
        },
    )
    .map_err(|error| error.to_string())?;
    let imported_snapshot = artifacts
        .snapshots
        .iter()
        .find(|snapshot| snapshot.route_name == params.connection_name)
        .ok_or_else(|| {
            format!(
                "imported ADS snapshot for connection '{}' was not generated",
                params.connection_name
            )
        })?;
    let snapshot_json = imported_snapshot
        .to_deterministic_json()
        .map_err(|error| format!("serialize ADS snapshot: {error}"))?;
    let generated = artifact_paths.generated.clone();
    let mut files = settle(
        project_root,
        &generated_name,
        Some(artifacts.generated_st.clone()),
    );
    files.retain(|(path, _)| *path != generated);
    files.extend([
        (generated, Some(artifacts.generated_st)),
        (artifact_paths.snapshot.clone(), Some(snapshot_json)),
        (artifact_paths.ads_toml.clone(), Some(artifacts.ads_toml)),
    ]);
    // The import also enables the ADS client where it writes (spec 25 §5.8), in the same change.
    let (runtime_toml, runtime_toml_error) =
        match super::super::comm_handlers::ads_runtime_enabled(project_root, "ads.toml") {
            Ok(text) => (text, None),
            Err(message) => (None, Some(message)),
        };
    let runtime_toml_changed = runtime_toml.is_some();
    files.extend(runtime_toml.map(|text| (project_root.join("runtime.toml"), Some(text))));
    super::super::write_project_files(&files)?;
    Ok(ImportSymbolsApplyReport {
        schema_version: 1,
        applied: true,
        lifecycle_effect: "restart_required",
        connection_name: params.connection_name,
        selected_count: artifacts.selected_count,
        added_variables: artifacts.added_variables,
        candidate_count,
        ads_toml_path: display_path(&artifact_paths.ads_toml),
        snapshot_path: display_path(&artifact_paths.snapshot),
        generated_path: display_path(&artifact_paths.generated),
        message:
            "Selected ADS symbols were written to ads.toml, cached snapshot, and generated ST."
                .to_string(),
        runtime_toml_changed,
        runtime_toml_error,
        route: None,
    })
}

fn build_import_route_plan(
    connection_name: &str,
    target: &TargetIdentity,
    local: &LocalIdentity,
    channel: CredentialChannelClassification,
) -> RoutePlan {
    build_route_plan(RoutePlanRequest {
        role: RoutePlanRole::Client,
        route_name: connection_name.to_string(),
        target: target.clone(),
        local: local.clone(),
        channel,
    })
}

fn route_missing_apply_report(
    connection_name: String,
    selected_count: usize,
    detail: String,
    route_plan: RoutePlan,
    paths: &ImportArtifactPaths,
) -> ImportSymbolsApplyReport {
    ImportSymbolsApplyReport {
        schema_version: 1,
        applied: false,
        lifecycle_effect: "blocked",
        connection_name,
        selected_count,
        added_variables: Vec::new(),
        candidate_count: 0,
        ads_toml_path: display_path(&paths.ads_toml),
        snapshot_path: display_path(&paths.snapshot),
        generated_path: display_path(&paths.generated),
        message: "ADS route is not ready; create or fix the route before adding tags.".to_string(),
        runtime_toml_changed: false,
        runtime_toml_error: None,
        route: Some(serde_json::json!({
            "status": "missing",
            "detail": detail,
            "action": "ads.route_plan",
            "route_plan": route_plan,
        })),
    }
}

fn selected_symbol_names(symbols: Vec<SelectedSymbol>) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for symbol in symbols {
        let value = match symbol {
            SelectedSymbol::Name(value) => value,
            SelectedSymbol::Object { path, name } => path.or(name).unwrap_or_default(),
        };
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err("symbols[] entries must include a non-empty path or name".to_string());
        }
        names.push(trimmed.to_string());
    }
    names.sort();
    names.dedup();
    Ok(names)
}

fn import_access(readable: bool, writable: bool, write_acknowledged: bool) -> PointAccess {
    if !write_acknowledged || !writable {
        PointAccess::Read
    } else if readable {
        PointAccess::ReadWrite
    } else {
        PointAccess::Write
    }
}

pub(super) fn load_project_snapshots(project_root: &Path) -> Result<Vec<SymbolSnapshot>, String> {
    let root = project_root.join("ads").join("snapshots");
    let entries = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("failed to read {}: {error}", root.display())),
    };
    let mut snapshots = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| {
            format!(
                "failed to read snapshot entry in {}: {error}",
                root.display()
            )
        })?;
        let path = entry.path();
        if !path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".symbols.json"))
        {
            continue;
        }
        let text = fs::read_to_string(&path)
            .map_err(|error| format!("failed to read {}: {error}", path.display()))?;
        let mut snapshot: SymbolSnapshot = serde_json::from_str(text.as_str())
            .map_err(|error| format!("failed to parse {}: {error}", path.display()))?;
        snapshot.canonicalize();
        snapshots.push(snapshot);
    }
    Ok(snapshots)
}

#[cfg(feature = "ads-wire")]
fn derive_local_identity_for_apply(target: &TargetIdentity) -> Result<LocalIdentity, String> {
    use std::net::{SocketAddr, ToSocketAddrs};

    use crate::ads::onboarding::{
        derive_runtime_identity_from_source, resolve_os_source_ip,
        runtime_address_candidates_from_interfaces, IdentityRequest,
    };

    let resolved_ip = if target.ip.parse::<std::net::IpAddr>().is_ok() {
        target.ip.clone()
    } else {
        (target.ip.as_str(), 48898)
            .to_socket_addrs()
            .map_err(|error| format!("resolve ADS target '{}': {error}", target.ip))?
            .map(|addr: SocketAddr| addr.ip().to_string())
            .next()
            .ok_or_else(|| format!("resolve ADS target '{}': no address found", target.ip))?
    };
    let candidates = runtime_address_candidates_from_interfaces()
        .map_err(|error| format!("enumerate local interfaces for ADS import: {error}"))?;
    let source_ip = resolve_os_source_ip(resolved_ip.as_str())
        .map_err(|error| format!("resolve local ADS source IP: {error}"))?;
    let nic = candidates
        .iter()
        .find(|candidate| candidate.ip == source_ip)
        .and_then(|candidate| candidate.nic.clone());
    derive_runtime_identity_from_source(
        &IdentityRequest {
            target_ip: resolved_ip,
            local_net_id_override: None,
        },
        source_ip,
        None,
        nic,
        candidates,
    )
    .map_err(|error| error.to_string())
}

#[cfg(not(feature = "ads-wire"))]
fn derive_local_identity_for_apply(_target: &TargetIdentity) -> Result<LocalIdentity, String> {
    Err("ads.import_symbols.apply needs local identity when trust-runtime is built without ads-wire"
        .to_string())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use serde_json::{json, Value};
    use trust_ads_core::{AdsDataTypeDescriptor, IecDataType, SymbolDescriptor, SymbolFlag};

    use super::*;

    #[test]
    fn import_symbols_apply_writes_exact_selected_symbols_to_project_files() {
        let root = temp_dir("ads-import-apply");
        let snapshot = SymbolSnapshot::new(
            "line1",
            vec![
                real_symbol("MAIN.Temperature"),
                real_symbol("GVL.Setpoint"),
                real_symbol("GVL.SetpointShadow"),
            ],
        );

        let report = apply_import_to_project(
            root.as_path(),
            serde_json::from_value(json!({
                "connection_name": "line1",
                "symbols": ["GVL.Setpoint"],
                "include_patterns": ["MAIN.*"],
                "name_prefix": "line1_",
                "target": target("5.23.91.12.1.1", "192.168.10.5"),
                "local": local("192.168.10.20.1.1"),
                "snapshot": snapshot
            }))
            .expect("params"),
        )
        .expect("apply import");

        assert!(report.applied);
        assert_eq!(report.selected_count, 1);
        assert_eq!(report.lifecycle_effect, "restart_required");
        let ads_toml = fs::read_to_string(root.join("ads.toml")).expect("read ads.toml");
        assert!(ads_toml.contains("symbol = \"GVL.Setpoint\""), "{ads_toml}");
        assert!(
            !ads_toml.contains("MAIN.Temperature"),
            "exact symbols[] must not be broadened by include_patterns: {ads_toml}"
        );
        assert!(
            !ads_toml.contains("GVL.SetpointShadow"),
            "exact symbols[] must not select similarly named symbols: {ads_toml}"
        );
        let generated =
            fs::read_to_string(root.join("src/generated/ads_generated.st")).expect("generated ST");
        assert!(generated.contains("line1_gvl_setpoint : REAL;"));
        assert!(!generated.contains("line1_main_temperature"));
        assert!(root.join("ads/snapshots/line1.symbols.json").is_file());
    }

    #[test]
    fn import_symbols_apply_acknowledged_writable_symbols_as_read_write() {
        let root = temp_dir("ads-import-apply-writable");
        let snapshot = SymbolSnapshot::new(
            "line1",
            vec![real_symbol("GVL.Setpoint").with_flag(SymbolFlag::Write)],
        );

        let report = apply_import_to_project(
            root.as_path(),
            serde_json::from_value(json!({
                "connection_name": "line1",
                "symbols": ["GVL.Setpoint"],
                "target": target("5.23.91.12.1.1", "192.168.10.5"),
                "local": local("192.168.10.20.1.1"),
                "snapshot": snapshot,
                "write_acknowledged": true
            }))
            .expect("params"),
        )
        .expect("apply import");

        assert!(report.applied);
        let ads_toml = fs::read_to_string(root.join("ads.toml")).expect("read ads.toml");
        assert!(ads_toml.contains("symbol = \"GVL.Setpoint\""), "{ads_toml}");
        assert!(ads_toml.contains("access = \"read_write\""), "{ads_toml}");
    }

    #[test]
    fn import_symbols_apply_rejects_absolute_output_path() {
        let root = temp_dir("ads-import-path-root");
        let outside = temp_dir("ads-import-path-outside").join("escaped.st");

        let error = apply_import_to_project(
            root.as_path(),
            import_params(json!({
                "generated_path": outside,
            })),
        )
        .expect_err("absolute output path must be rejected");

        assert!(error.contains("relative"), "{error}");
        assert!(!outside.exists(), "import wrote outside the project root");
    }

    #[test]
    fn import_symbols_apply_rejects_parent_path_traversal() {
        let root = temp_dir("ads-import-parent-path");

        let error = apply_import_to_project(
            root.as_path(),
            import_params(json!({
                "snapshot_path": "ads/../../escaped.symbols.json",
            })),
        )
        .expect_err("parent traversal must be rejected");

        assert!(error.contains("project root"), "{error}");
        assert!(!root.join("escaped.symbols.json").exists());
    }

    #[cfg(unix)]
    #[test]
    fn import_symbols_apply_rejects_symlink_path_escape() {
        use std::os::unix::fs::symlink;

        let root = temp_dir("ads-import-symlink-root");
        let outside = temp_dir("ads-import-symlink-outside");
        symlink(&outside, root.join("linked")).expect("create project symlink");

        let error = apply_import_to_project(
            root.as_path(),
            import_params(json!({
                "generated_path": "linked/escaped.st",
            })),
        )
        .expect_err("symlink output path must be rejected");

        assert!(error.contains("symbolic link"), "{error}");
        assert!(!outside.join("escaped.st").exists());
    }

    #[test]
    fn import_symbols_apply_rejects_connection_name_as_snapshot_path() {
        let root = temp_dir("ads-import-connection-path");
        let escaped_stem = format!(
            "{}-escaped",
            root.file_name()
                .and_then(|name| name.to_str())
                .expect("temporary root name")
        );
        let connection_name = format!("../../../{escaped_stem}");

        let error = apply_import_to_project(
            root.as_path(),
            import_params(json!({
                "connection_name": connection_name,
                "snapshot": SymbolSnapshot::new(
                    format!("../../../{escaped_stem}"),
                    vec![real_symbol("MAIN.Temperature")],
                ),
            })),
        )
        .expect_err("connection name path syntax must be rejected");

        assert!(error.contains("connection_name"), "{error}");
        assert!(!root
            .parent()
            .unwrap_or(root.as_path())
            .join(format!("{escaped_stem}.symbols.json"))
            .exists());
    }

    #[test]
    fn import_symbols_apply_rejects_colliding_artifact_paths() {
        let root = temp_dir("ads-import-colliding-paths");

        let error = apply_import_to_project(
            root.as_path(),
            import_params(json!({
                "ads_toml_path": "ads/snapshots/import.symbols.json",
                "snapshot_path": "ads/snapshots/import.symbols.json",
                "generated_path": "ads/snapshots/import.symbols.json",
            })),
        )
        .expect_err("colliding artifacts must be rejected");

        assert!(error.contains("distinct"), "{error}");
        assert!(!root.join("ads/snapshots/import.symbols.json").exists());
    }

    #[test]
    fn import_symbols_apply_preserves_different_generated_source() {
        let root = temp_dir("ads-import-generated-overwrite");
        let generated = root.join("src/generated/ads_generated.st");
        fs::create_dir_all(generated.parent().expect("generated parent"))
            .expect("create generated parent");
        fs::write(&generated, "operator-authored source\n").expect("write existing source");

        let error = apply_import_to_project(root.as_path(), import_params(json!({})))
            .expect_err("different generated source must not be overwritten");

        assert!(error.contains("generated ST"), "{error}");
        assert_eq!(
            fs::read_to_string(&generated).expect("read preserved source"),
            "operator-authored source\n"
        );
        assert!(!root.join("ads.toml").exists());
        assert!(!root.join("ads/snapshots/line1.symbols.json").exists());
    }

    #[test]
    fn import_symbols_apply_accepts_identical_generated_source() {
        let root = temp_dir("ads-import-generated-identical");
        apply_import_to_project(root.as_path(), import_params(json!({}))).expect("initial import");
        let expected = fs::read_to_string(root.join("src/generated/ads_generated.st"))
            .expect("read initial generated source");

        apply_import_to_project(root.as_path(), import_params(json!({})))
            .expect("byte-identical generated source is safe");

        assert_eq!(
            fs::read_to_string(root.join("src/generated/ads_generated.st"))
                .expect("read repeated generated source"),
            expected
        );
    }

    #[test]
    fn import_symbols_apply_updates_valid_current_generated_source() {
        let root = temp_dir("ads-import-generated-update");
        apply_import_to_project(
            root.as_path(),
            import_params(json!({
                "snapshot_path": "ads/snapshots/custom-line1.symbols.json",
            })),
        )
        .expect("initial import with discoverable custom snapshot name");

        let report = apply_import_to_project(
            root.as_path(),
            import_params(json!({
                "connection_name": "line2",
                "symbols": ["MAIN.Pressure"],
                "snapshot": SymbolSnapshot::new(
                    "line2",
                    vec![real_symbol("MAIN.Pressure")],
                ),
            })),
        )
        .expect("follow-up import may update valid generated source");

        assert_eq!(report.connection_name, "line2");
        let generated = fs::read_to_string(root.join("src/generated/ads_generated.st"))
            .expect("read updated generated source");
        assert!(generated.contains("main_temperature : REAL;"));
        assert!(generated.contains("main_pressure : REAL;"));
    }

    #[test]
    fn import_symbols_apply_rejects_undiscoverable_snapshot_path() {
        let root = temp_dir("ads-import-undiscoverable-snapshot");

        let error = apply_import_to_project(
            root.as_path(),
            import_params(json!({
                "snapshot_path": "cache/line1.symbols.json",
            })),
        )
        .expect_err("snapshot outside canonical cache must be rejected");

        assert!(error.contains("ads/snapshots"), "{error}");
        assert!(!root.join("cache/line1.symbols.json").exists());
        assert!(!root.join("ads.toml").exists());
    }

    #[test]
    fn import_symbols_apply_acknowledged_write_only_symbol_as_write() {
        let root = temp_dir("ads-import-write-only");
        let write_only = SymbolDescriptor::new(
            "GVL.Command",
            AdsDataTypeDescriptor::scalar("REAL", IecDataType::Real),
            0x4020,
            0,
            4,
        )
        .with_flag(SymbolFlag::Write);

        apply_import_to_project(
            root.as_path(),
            import_params(json!({
                "symbols": ["GVL.Command"],
                "snapshot": SymbolSnapshot::new("line1", vec![write_only]),
                "write_acknowledged": true,
            })),
        )
        .expect("acknowledged write-only symbol import");

        let ads_toml = fs::read_to_string(root.join("ads.toml")).expect("read ads.toml");
        assert!(ads_toml.contains("access = \"write\""), "{ads_toml}");
        assert!(!ads_toml.contains("access = \"read_write\""), "{ads_toml}");
    }

    #[test]
    fn import_symbols_apply_route_missing_report_carries_route_plan() {
        let root = temp_dir("ads-import-route-missing");
        let target = target("100.67.6.217.1.1", "192.168.77.11");
        let local = local("192.168.77.10.1.1");
        let route_plan = build_import_route_plan(
            "line1",
            &target,
            &local,
            CredentialChannelClassification::TrustedSameHost,
        );

        let report = route_missing_apply_report(
            "line1".to_string(),
            2,
            "NoSymbols: upload ADS symbol table: receiving reply (route set?): timed out"
                .to_string(),
            route_plan,
            &ImportArtifactPaths::resolve(root.as_path(), &import_params(json!({})))
                .expect("artifact paths"),
        );
        let value = serde_json::to_value(report).expect("report json");

        assert_eq!(
            value.pointer("/applied").and_then(Value::as_bool),
            Some(false)
        );
        assert_eq!(
            value.pointer("/lifecycle_effect").and_then(Value::as_str),
            Some("blocked")
        );
        assert_eq!(
            value.pointer("/route/status").and_then(Value::as_str),
            Some("missing")
        );
        assert_eq!(
            value.pointer("/route/action").and_then(Value::as_str),
            Some("ads.route_plan")
        );
        assert_eq!(
            value
                .pointer("/route/route_plan/target/ams_net_id")
                .and_then(Value::as_str),
            Some("100.67.6.217.1.1")
        );
        assert!(value
            .pointer("/route/detail")
            .and_then(Value::as_str)
            .is_some_and(|detail| detail.contains("timed out")));
    }

    #[test]
    fn ads_tags_add_enables_runtime_ads_offline_and_live() {
        // spec 25 §5.8: an ADS tag import enables [runtime.ads] where it writes.
        let live_root = temp_dir("ads-tags-enable-live");
        fs::write(
            live_root.join("runtime.toml"),
            concat!(
                "[bundle]\n",
                "version = 1\n",
                "\n",
                "[runtime.ads]\n",
                "enabled = false\n",
                "config_path = \"other.toml\"\n",
            ),
        )
        .expect("write live runtime.toml");

        let live = apply_import_to_project(live_root.as_path(), import_params(json!({})))
            .expect("live ADS tag import");
        assert!(live.applied, "the live import must apply");
        assert!(
            live.runtime_toml_changed,
            "the live import must enable [runtime.ads]"
        );
        let live_runtime =
            fs::read_to_string(live_root.join("runtime.toml")).expect("read live runtime.toml");
        assert!(live_runtime.contains("[runtime.ads]\n"), "{live_runtime}");
        assert!(
            live_runtime.contains("\nenabled = true\n"),
            "{live_runtime}"
        );
        assert!(
            live_runtime.contains("\nconfig_path = \"ads.toml\"\n"),
            "{live_runtime}"
        );
        assert!(
            live_runtime.contains("\nworker_tick_interval_ms = 20\n"),
            "{live_runtime}"
        );

        // The offline `trust-runtime ads import-symbols` command calls this same
        // enabling step after it writes its artifacts.
        let offline_root = temp_dir("ads-tags-enable-offline");
        fs::write(offline_root.join("runtime.toml"), "[bundle]\nversion = 1\n")
            .expect("write offline runtime.toml");
        let changed =
            crate::control::offline_ads_ensure_runtime_enabled(offline_root.as_path(), "ads.toml")
                .expect("enable ADS runtime offline");
        assert!(changed, "the offline import must enable [runtime.ads]");
        let offline_runtime =
            fs::read_to_string(offline_root.join("runtime.toml")).expect("read runtime.toml");
        assert!(
            offline_runtime.contains("[runtime.ads]\n"),
            "{offline_runtime}"
        );
        assert!(
            offline_runtime.contains("\nenabled = true\n"),
            "{offline_runtime}"
        );
        assert!(
            offline_runtime.contains("\nconfig_path = \"ads.toml\"\n"),
            "{offline_runtime}"
        );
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

    fn import_params(overrides: Value) -> ImportSymbolsApplyControlParams {
        let mut value = json!({
            "connection_name": "line1",
            "symbols": ["MAIN.Temperature"],
            "target": target("5.23.91.12.1.1", "192.168.10.5"),
            "local": local("192.168.10.20.1.1"),
            "snapshot": SymbolSnapshot::new(
                "line1",
                vec![real_symbol("MAIN.Temperature")],
            ),
        });
        let object = value.as_object_mut().expect("base params object");
        for (key, value) in overrides.as_object().expect("override params object") {
            object.insert(key.clone(), value.clone());
        }
        serde_json::from_value(value).expect("import params")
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

    fn temp_dir(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = trust_test_support::unique_temp_path(&format!("trust-{name}-{stamp}"));
        fs::create_dir_all(&path).expect("create temp dir");
        path
    }
}
