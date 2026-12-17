fn parse_s7_section(section: Option<S7Section>) -> Result<S7RuntimeConfig, RuntimeError> {
    let section = section.unwrap_or(S7Section {
        enabled: Some(false),
        config_path: Some("s7.toml".to_string()),
    });
    let config_path = parse_optional_path("runtime.s7.config_path", section.config_path)?
        .unwrap_or_else(|| PathBuf::from("s7.toml"));

    Ok(S7RuntimeConfig {
        enabled: section.enabled.unwrap_or(false),
        config_path,
    })
}
