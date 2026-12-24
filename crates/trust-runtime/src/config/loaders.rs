impl RuntimeBundle {
    pub fn load(root: impl AsRef<Path>) -> Result<Self, RuntimeError> {
        Self::read(root.as_ref(), true).map(|(bundle, _)| bundle)
    }

    /// The project that `trust-runtime run` starts (specification 11 §6.8, the first bullet):
    /// [`Self::load`], except that a folder with no program image, or with one that its deployment
    /// record refuses, loads all the same, with an empty `image`, and the reason it has no program,
    /// which is the text `load` refuses it with; the folder's files stay as they are (specification
    /// 34 STATE-08). Its configuration is read and checked as `load` reads it, so a folder with an
    /// invalid `runtime.toml` or `io.toml` is still refused.
    ///
    /// # Errors
    ///
    /// The refusals of [`Self::load`] other than those of the program image and its record.
    pub fn load_for_run(root: impl AsRef<Path>) -> Result<(Self, Option<String>), RuntimeError> {
        Self::read(root.as_ref(), false)
    }

    /// The project in `root`, and why it holds no program image when it holds none. A project
    /// without one is refused when `program_required`, at the step where `load` has always refused
    /// it, before its configuration is read.
    fn read(root: &Path, program_required: bool) -> Result<(Self, Option<String>), RuntimeError> {
        let root = root.to_path_buf();
        if !root.is_dir() {
            return Err(RuntimeError::InvalidBundle(
                format!("project folder not found: {}", root.display()).into(),
            ));
        }
        let runtime_path = root.join("runtime.toml");
        let io_path = root.join("io.toml");
        let simulation_path = root.join("simulation.toml");
        // The program a computer runs is the project's program image (specification 44 §8.8,
        // NX-15); a project that holds only the bytecode engine's `program.stbc` is built again.
        let image_path = root.join(crate::native::PROGRAM_IMAGE_FILE);

        if !runtime_path.is_file() {
            return Err(RuntimeError::InvalidBundle(
                format!(
                    "missing runtime.toml at {} (run `trust-runtime` to auto-create a project folder)",
                    runtime_path.display()
                )
                .into(),
            ));
        }
        let missing_program = missing_program_reason(&root);
        if program_required && let Some(reason) = &missing_program {
            return Err(RuntimeError::InvalidBundle(reason.as_str().into()));
        }

        let runtime = RuntimeConfig::load(&runtime_path)?;
        let io = if io_path.is_file() {
            IoConfig::load(&io_path)?
        } else if let Some(system_io) = load_system_io_config()? {
            system_io
        } else {
            return Err(RuntimeError::InvalidBundle(
                format!(
                    "missing io.toml at {} and no system io config at {} (run `trust-runtime setup` or `trust-runtime`)",
                    io_path.display(),
                    system_io_config_path().display()
                )
                .into(),
            ));
        };
        let project = Self::without_program(&root, runtime, io)?;
        let (image, missing_program) = if missing_program.is_some() {
            (Vec::new(), missing_program)
        } else {
            let image = std::fs::read(&image_path).map_err(|err| {
                RuntimeError::InvalidBundle(
                    format!(
                        "failed to read {}: {err}",
                        crate::native::PROGRAM_IMAGE_FILE
                    )
                    .into(),
                )
            })?;
            match crate::deployment::admit_project_image(&root, &image) {
                Ok(()) => (image, None),
                // A launch starts without the program that the record refuses, as a chip's boot
                // does (specification 34 STATE-08); `load` refuses the project.
                Err(refusal) if !program_required => (Vec::new(), Some(refusal.to_string())),
                Err(refusal) => return Err(refusal),
            }
        };
        let simulation = SimulationConfig::load_optional(&simulation_path)?;

        let bundle = Self {
            simulation,
            image,
            ..project
        };
        Ok((bundle, missing_program))
    }

    /// The project in `root` with the settings `runtime` and `io` and the clients that they turn
    /// on, without a program or a simulation, which the caller has: the Simulator builds its
    /// program from the sources.
    ///
    /// # Errors
    ///
    /// The refusal of a client's file that is missing or that the runtime does not take.
    pub fn without_program(
        root: &Path,
        runtime: RuntimeConfig,
        io: IoConfig,
    ) -> Result<Self, RuntimeError> {
        let ads = load_bundle_ads_config(root, &runtime)?;
        let enip = load_bundle_enip_config(root, &runtime)?;
        let opcua_client = load_bundle_opcua_client_config(root, &runtime)?;
        let s7 = load_bundle_s7_config(root, &runtime)?;
        Ok(Self {
            root: root.to_path_buf(),
            runtime,
            io,
            ads: ads.as_ref().map(|loaded| loaded.config.clone()),
            ads_config_hash: ads.map(|loaded| loaded.config_hash),
            enip,
            opcua_client: opcua_client.as_ref().map(|loaded| loaded.config.clone()),
            opcua_client_config_hash: opcua_client.map(|loaded| loaded.config_hash),
            s7: s7.as_ref().map(|loaded| loaded.config.clone()),
            s7_config_hash: s7.map(|loaded| loaded.config_hash),
            simulation: None,
            image: Vec::new(),
        })
    }
}

/// Why the project folder `root` holds no program, when it holds none: the project's program is its
/// image, `program.tpi`, and a folder that holds only the bytecode engine's `program.stbc` is built
/// again (specification 11 §6.8; specification 44 §8.8, NX-15).
fn missing_program_reason(root: &Path) -> Option<String> {
    let image_path = root.join(crate::native::PROGRAM_IMAGE_FILE);
    if image_path.is_file() {
        return None;
    }
    Some(if root.join("program.stbc").is_file() {
        format!(
            "the project holds program.stbc of the bytecode engine, which this runtime does not run: rebuild the project with `trust-runtime build --project {}`",
            root.display()
        )
    } else {
        format!(
            "missing {} at {} (run `trust-runtime build` to build the project)",
            crate::native::PROGRAM_IMAGE_FILE,
            image_path.display()
        )
    })
}

impl RuntimeConfig {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, RuntimeError> {
        let text = std::fs::read_to_string(path.as_ref())
            .map_err(|err| RuntimeError::InvalidConfig(format!("runtime.toml: {err}").into()))?;
        Self::from_text(&text)
    }

    /// The configuration that `text`, a `runtime.toml`'s text, gives.
    pub(crate) fn from_text(text: &str) -> Result<Self, RuntimeError> {
        parser::parse_runtime_toml_from_text(text, "runtime.toml")
    }
}

impl IoConfig {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, RuntimeError> {
        let text = std::fs::read_to_string(path.as_ref())
            .map_err(|err| RuntimeError::InvalidConfig(format!("io.toml: {err}").into()))?;
        Self::from_text(&text)
    }

    /// The configuration that `text`, an `io.toml`'s text, gives.
    pub(crate) fn from_text(text: &str) -> Result<Self, RuntimeError> {
        parser::parse_io_toml_from_text(text, "io.toml")
    }
}

#[must_use]
pub fn system_io_config_path() -> PathBuf {
    PathBuf::from(SYSTEM_IO_CONFIG_PATH)
}

pub fn load_system_io_config() -> Result<Option<IoConfig>, RuntimeError> {
    let path = system_io_config_path();
    if !path.is_file() {
        return Ok(None);
    }
    IoConfig::load(path).map(Some)
}

struct LoadedAdsConfig {
    config: crate::ads::AdsClientConfig,
    config_hash: String,
}

struct LoadedOpcUaClientConfig {
    config: crate::opcua::OpcUaClientConfig,
    config_hash: String,
}

struct LoadedS7Config {
    config: crate::s7::S7Config,
    config_hash: String,
}

fn load_bundle_ads_config(
    root: &Path,
    runtime: &RuntimeConfig,
) -> Result<Option<LoadedAdsConfig>, RuntimeError> {
    if !runtime.ads.enabled {
        return Ok(None);
    }
    let ads_path = if runtime.ads.config_path.is_relative() {
        root.join(&runtime.ads.config_path)
    } else {
        runtime.ads.config_path.clone()
    };
    if !ads_path.is_file() {
        return Err(RuntimeError::InvalidBundle(
            format!(
                "runtime.ads.enabled=true but ADS config is missing at {}",
                ads_path.display()
            )
            .into(),
        ));
    }
    let text = std::fs::read_to_string(&ads_path).map_err(|err| {
        RuntimeError::InvalidConfig(format!("{}: {err}", ads_path.display()).into())
    })?;
    let config_hash = crate::ads::diagnostics::sha256_evidence_hash(text.as_bytes());
    let config = crate::ads::parse_ads_toml(&text)?;
    Ok(Some(LoadedAdsConfig {
        config,
        config_hash,
    }))
}

/// The connections of `enip.toml` when `[runtime.enip]` is on; a missing or malformed file stops
/// the start (specification 50 §5 item 1).
fn load_bundle_enip_config(
    root: &Path,
    runtime: &RuntimeConfig,
) -> Result<Option<crate::enip::EnipConfig>, RuntimeError> {
    if !runtime.enip.enabled {
        return Ok(None);
    }
    let config_path = if runtime.enip.config_path.is_relative() {
        root.join(&runtime.enip.config_path)
    } else {
        runtime.enip.config_path.clone()
    };
    if !config_path.is_file() {
        return Err(RuntimeError::InvalidBundle(
            format!(
                "runtime.enip.enabled=true but the EtherNet/IP config is missing at {}",
                config_path.display()
            )
            .into(),
        ));
    }
    let text = std::fs::read_to_string(&config_path).map_err(|err| {
        RuntimeError::InvalidConfig(format!("{}: {err}", config_path.display()).into())
    })?;
    crate::enip::parse_enip_toml(&text).map(Some)
}

fn load_bundle_opcua_client_config(
    root: &Path,
    runtime: &RuntimeConfig,
) -> Result<Option<LoadedOpcUaClientConfig>, RuntimeError> {
    if !runtime.opcua_client.enabled {
        return Ok(None);
    }
    let config_path = if runtime.opcua_client.config_path.is_relative() {
        root.join(&runtime.opcua_client.config_path)
    } else {
        runtime.opcua_client.config_path.clone()
    };
    if !config_path.is_file() {
        return Err(RuntimeError::InvalidBundle(
            format!(
                "runtime.opcua_client.enabled=true but OPC UA client config is missing at {}",
                config_path.display()
            )
            .into(),
        ));
    }
    let text = std::fs::read_to_string(&config_path).map_err(|err| {
        RuntimeError::InvalidConfig(format!("{}: {err}", config_path.display()).into())
    })?;
    let config_hash = crate::ads::diagnostics::sha256_evidence_hash(text.as_bytes());
    let config = crate::opcua::parse_opcua_client_toml(&text)?;
    Ok(Some(LoadedOpcUaClientConfig {
        config,
        config_hash,
    }))
}

/// The connections of the bundle's `s7.toml`, when `[runtime.s7]` switches them on (specification
/// 51 §4 item 5): the file is read and refused as a whole before any connection opens.
fn load_bundle_s7_config(
    root: &Path,
    runtime: &RuntimeConfig,
) -> Result<Option<LoadedS7Config>, RuntimeError> {
    if !runtime.s7.enabled {
        return Ok(None);
    }
    let config_path = if runtime.s7.config_path.is_relative() {
        root.join(&runtime.s7.config_path)
    } else {
        runtime.s7.config_path.clone()
    };
    if !config_path.is_file() {
        return Err(RuntimeError::InvalidBundle(
            format!(
                "runtime.s7.enabled=true but S7 config is missing at {}",
                config_path.display()
            )
            .into(),
        ));
    }
    let text = std::fs::read_to_string(&config_path).map_err(|err| {
        RuntimeError::InvalidConfig(format!("{}: {err}", config_path.display()).into())
    })?;
    let config_hash = crate::ads::diagnostics::sha256_evidence_hash(text.as_bytes());
    let config = crate::s7::parse_s7_toml(&text)
        .map_err(|error| RuntimeError::InvalidConfig(error.0.into()))?;
    Ok(Some(LoadedS7Config {
        config,
        config_hash,
    }))
}

pub fn validate_runtime_toml_text(text: &str) -> Result<(), RuntimeError> {
    parser::parse_runtime_toml_from_text(text, "runtime.toml").map(|_| ())
}

pub fn validate_io_toml_text(text: &str) -> Result<(), RuntimeError> {
    parser::parse_io_toml_from_text(text, "io.toml").map(|_| ())
}

/// The I/O configuration that `text`, an `io.toml`, holds.
///
/// # Errors
///
/// The refusal of [`validate_io_toml_text`].
pub(crate) fn io_config_from_text(text: &str) -> Result<IoConfig, RuntimeError> {
    parser::parse_io_toml_from_text(text, "io.toml")
}

/// Whether the EtherNet/IP driver takes `text`, an `enip.toml`, as it reads the file when it
/// starts (specification 50 §5 item 2).
///
/// # Errors
///
/// The refusal of the text, naming the connection, the point and the key.
pub fn validate_enip_toml_text(text: &str) -> Result<(), RuntimeError> {
    crate::enip::parse_enip_toml(text).map(|_| ())
}

pub fn validate_opcua_client_toml_text(text: &str) -> Result<(), RuntimeError> {
    crate::opcua::parse_opcua_client_toml(text).map(|_| ())
}

/// Whether the simulation takes `text`, a `simulation.toml`, as it reads the file when it starts.
///
/// # Errors
///
/// The simulation's refusal of the text.
pub fn validate_simulation_toml_text(text: &str) -> Result<(), RuntimeError> {
    crate::simulation::SimulationConfig::from_toml_text(text, "simulation.toml").map(|_| ())
}
