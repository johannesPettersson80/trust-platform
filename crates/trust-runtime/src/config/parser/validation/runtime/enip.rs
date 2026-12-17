fn parse_enip_section(section: Option<EnipSection>) -> Result<EnipRuntimeConfig, RuntimeError> {
    let section = section.unwrap_or(EnipSection {
        enabled: Some(false),
        config_path: Some("enip.toml".to_string()),
    });
    let config_path = parse_optional_path("runtime.enip.config_path", section.config_path)?
        .unwrap_or_else(|| PathBuf::from("enip.toml"));

    Ok(EnipRuntimeConfig {
        enabled: section.enabled.unwrap_or(false),
        config_path,
    })
}
