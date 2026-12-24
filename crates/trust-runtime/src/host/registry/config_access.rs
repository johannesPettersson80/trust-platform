fn write_registry_config(
    registry_root: &Path,
    section: &RegistryTomlSection,
) -> anyhow::Result<()> {
    let text = toml::to_string_pretty(&RegistryTomlFile {
        registry: section.clone(),
    })?;
    fs::write(registry_config_path(registry_root), text)
        .with_context(|| format!("failed to write {}", REGISTRY_CONFIG_FILE))?;
    Ok(())
}

fn load_registry_config(registry_root: &Path) -> anyhow::Result<RegistryTomlSection> {
    let path = registry_config_path(registry_root);
    if !path.is_file() {
        anyhow::bail!(
            "registry config missing at {} (run `trust-runtime registry init`)",
            path.display()
        );
    }
    let text = fs::read_to_string(&path)
        .with_context(|| format!("failed to read registry config {}", path.display()))?;
    let parsed: RegistryTomlFile = toml::from_str(&text)
        .with_context(|| format!("failed to parse registry config {}", path.display()))?;
    enforce_private_contract(&parsed.registry)?;
    Ok(parsed.registry)
}

fn enforce_private_contract(section: &RegistryTomlSection) -> anyhow::Result<()> {
    if section.version != REGISTRY_SCHEMA_VERSION {
        anyhow::bail!(
            "unsupported registry schema version {} (expected {})",
            section.version,
            REGISTRY_SCHEMA_VERSION
        );
    }
    if matches!(section.visibility, RegistryVisibility::Private)
        && section
            .auth_token
            .as_deref()
            .unwrap_or_default()
            .trim()
            .is_empty()
    {
        anyhow::bail!("private registry requires non-empty auth_token");
    }
    Ok(())
}

fn ensure_access(section: &RegistryTomlSection, token: Option<&str>) -> anyhow::Result<()> {
    if !matches!(section.visibility, RegistryVisibility::Private) {
        return Ok(());
    }
    let Some(expected) = section.auth_token.as_deref() else {
        anyhow::bail!("private registry requires auth_token");
    };
    let provided = token.unwrap_or_default().trim();
    if provided != expected {
        anyhow::bail!("unauthorized: invalid registry token");
    }
    Ok(())
}

/// The same access settings the registry reader accepts.
#[must_use]
pub fn registry_settings_schema() -> serde_json::Value {
    schemars::schema_for!(RegistryTomlFile).into()
}

/// Validate a registry edit without reinitializing or publishing packages.
///
/// # Errors
/// A damaged store or an invalid access setting. Parser diagnostics can
/// contain access tokens and must never cross the editor boundary.
pub fn check_registry_settings(root: &Path, text: &str) -> Result<(), String> {
    let bad_store = "Select an existing registry with a valid registry.toml, index.json and packages directory.";
    for file in [registry_config_path(root), registry_index_path(root)] {
        if !fs::symlink_metadata(file).is_ok_and(|entry|entry.is_file()) {
            return Err(bad_store.to_owned());
        }
    }
    if !fs::symlink_metadata(registry_packages_path(root)).is_ok_and(|entry|entry.is_dir()) {
        return Err(bad_store.to_owned());
    }
    load_registry_config(root).map_err(|_| bad_store.to_owned())?;
    load_registry_index(root).map_err(|_| bad_store.to_owned())?;
    let parsed: RegistryTomlFile = toml::from_str(text)
        .map_err(|_| "Check the registry visibility and access token.")?;
    enforce_private_contract(&parsed.registry).map_err(|error| error.to_string())?;
    if parsed.registry.auth_token.as_deref().is_some_and(|s| s.trim() != s) {
        return Err("Remove spaces before or after the registry access token.".to_owned());
    }
    Ok(())
}
