fn validate_bundle(bundle: &RuntimeBundle) -> anyhow::Result<()> {
    // The computer whose runtime this is starts from the store that the bundle goes into, so it must
    // implement what the project's configuration needs (specification 34 §5.1.1).
    trust_runtime::components::admit_configuration(&bundle.runtime, &bundle.io)?;
    let registry = IoDriverRegistry::default_registry();
    for driver in &bundle.io.drivers {
        if !driver.enabled {
            continue;
        }
        let params = trust_runtime::io::params_in_project(&driver.name, &driver.params, &bundle.root);
        registry
            .validate(driver.name.as_str(), &params)
            .map_err(anyhow::Error::from)?;
    }
    // The program image is admitted as the computer admits it at its start (specification 44
    // §10.2, §8.8).
    trust_runtime::native::admit_on_this_computer(&bundle.image)?;
    Ok(())
}

#[cfg(test)]
fn update_symlink(link: &Path, target: &Path) -> anyhow::Result<()> {
    let target = target.canonicalize().map_err(|error| {
        anyhow::anyhow!("resolve deployment target '{}': {error}", target.display())
    })?;
    replace_symlink(link, &target)?;
    Ok(())
}
