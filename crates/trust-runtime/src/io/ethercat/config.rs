/// The keys of the driver's `io.params` (specification 11 §6.5). `selected_channels` holds the
/// channels that Devices & Connections picked (specification 25 §5.4), which the driver does not
/// read.
const KEYS: [&str; 10] = [
    "adapter",
    "cycle_warn_ms",
    "mock_fail_read",
    "mock_fail_write",
    "mock_inputs",
    "mock_latency_ms",
    "modules",
    "on_error",
    "selected_channels",
    "timeout_ms",
];
/// The keys of an entry of `modules`.
const MODULE_KEYS: [&str; 3] = ["channels", "model", "slot"];

impl EthercatConfig {
    pub fn from_params(value: &toml::Value) -> Result<Self, RuntimeError> {
        refuse_unknown_keys(value)?;
        let parsed: EthercatToml = value
            .clone()
            .try_into()
            .map_err(|err| RuntimeError::InvalidConfig(format!("io.params: {err}").into()))?;

        let adapter = parsed
            .adapter
            .unwrap_or_else(|| "mock".to_string())
            .trim()
            .to_string();
        if adapter.is_empty() {
            return Err(RuntimeError::InvalidConfig(
                "io.params.adapter must not be empty".into(),
            ));
        }

        let timeout = StdDuration::from_millis(parsed.timeout_ms.unwrap_or(250).max(1));
        let cycle_warn = StdDuration::from_millis(parsed.cycle_warn_ms.unwrap_or(5).max(1));
        let on_error = parsed
            .on_error
            .as_deref()
            .map(IoDriverErrorPolicy::parse)
            .transpose()?
            .unwrap_or(IoDriverErrorPolicy::Fault);

        let modules = parse_modules(parsed.modules)?;
        let (expected_input_bytes, expected_output_bytes) = expected_image_sizes(&modules);
        let mock_inputs = parse_mock_inputs(parsed.mock_inputs)?;

        Ok(Self {
            adapter: SmolStr::new(adapter),
            timeout,
            cycle_warn,
            on_error,
            modules,
            expected_input_bytes,
            expected_output_bytes,
            mock_inputs,
            mock_latency: StdDuration::from_millis(parsed.mock_latency_ms.unwrap_or(0)),
            mock_fail_read: parsed.mock_fail_read.unwrap_or(false),
            mock_fail_write: parsed.mock_fail_write.unwrap_or(false),
        })
    }
}

/// Refuses a key of `io.params`, or of an entry of its `modules`, that the driver does not take
/// (specification 11 §6.5). A value of another shape is left to the parse, which refuses it.
fn refuse_unknown_keys(value: &toml::Value) -> Result<(), RuntimeError> {
    let Some(table) = value.as_table() else {
        return Ok(());
    };
    super::param_keys::only(table, &KEYS, "", "the ethercat driver")?;
    if let Some(toml::Value::Array(modules)) = table.get("modules") {
        for (index, module) in modules.iter().enumerate() {
            if let toml::Value::Table(module) = module {
                super::param_keys::only(
                    module,
                    &MODULE_KEYS,
                    &format!("modules[{index}]."),
                    "an ethercat module",
                )?;
            }
        }
    }
    Ok(())
}

fn parse_modules(
    modules: Option<Vec<EthercatModuleToml>>,
) -> Result<Vec<EthercatModuleConfig>, RuntimeError> {
    let modules = modules.unwrap_or_else(default_modules);
    if modules.is_empty() {
        return Err(RuntimeError::InvalidConfig(
            "io.params.modules must contain at least one module".into(),
        ));
    }
    let mut normalized = modules
        .into_iter()
        .enumerate()
        .map(|(idx, module)| {
            let model = module.model.trim().to_ascii_uppercase();
            if model.is_empty() {
                return Err(RuntimeError::InvalidConfig(
                    format!("io.params.modules[{idx}].model must not be empty").into(),
                ));
            }
            let kind = module_kind(&model).ok_or_else(|| {
                RuntimeError::InvalidConfig(
                    format!(
                        "io.params.modules[{idx}].model: {model} at place {idx}: {ETHERCAT_MODULES}"
                    )
                    .into(),
                )
            })?;
            let slot = module.slot.unwrap_or(idx as u16);
            let channels = module
                .channels
                .unwrap_or_else(|| default_channels_for_kind(kind))
                .max(1);
            if matches!(kind, EthercatModuleKind::Coupler) && channels != 1 {
                return Err(RuntimeError::InvalidConfig(
                    format!(
                        "io.params.modules[{idx}].channels: {model} is the coupler, which has no \
                         channels"
                    )
                    .into(),
                ));
            }
            Ok(EthercatModuleConfig {
                model: SmolStr::new(model),
                slot,
                channels,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    normalized.sort_by_key(|module| module.slot);
    Ok(normalized)
}

/// The bytes of the chain in each direction: each terminal takes whole bytes of its own, as it does on
/// the bus.
fn expected_image_sizes(modules: &[EthercatModuleConfig]) -> (usize, usize) {
    modules.iter().fold((0usize, 0usize), |sizes, module| {
        let (input, output) = module_io_bits(module);
        (
            sizes.0.saturating_add(input.div_ceil(8)),
            sizes.1.saturating_add(output.div_ceil(8)),
        )
    })
}

fn module_io_bits(module: &EthercatModuleConfig) -> (usize, usize) {
    match module_kind(module.model.as_str()) {
        Some(EthercatModuleKind::Coupler) | None => (0, 0),
        Some(EthercatModuleKind::DigitalInput) => (module.channels as usize, 0),
        Some(EthercatModuleKind::DigitalOutput) => (0, module.channels as usize),
    }
}

fn parse_mock_inputs(inputs: Option<Vec<String>>) -> Result<Vec<Vec<u8>>, RuntimeError> {
    let Some(inputs) = inputs else {
        return Ok(Vec::new());
    };
    inputs
        .into_iter()
        .enumerate()
        .map(|(idx, text)| {
            parse_hex_bytes(&text).map_err(|err| {
                RuntimeError::InvalidConfig(
                    format!("io.params.mock_inputs[{idx}] invalid hex payload: {err}").into(),
                )
            })
        })
        .collect()
}

/// The bytes of a frame of `mock_inputs`: two hex digits a byte, white space such as spaces
/// skipped (specification 11 §6.5). Any other character, one that is not ASCII among them, is
/// refused, and so is an odd number of digits.
fn parse_hex_bytes(text: &str) -> Result<Vec<u8>, &'static str> {
    let compact = text
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect::<Vec<char>>();
    if compact.len() % 2 != 0 {
        return Err("expected even number of hex characters");
    }
    let digit = |ch: char| {
        ch.to_digit(16)
            .and_then(|value| u8::try_from(value).ok())
            .ok_or("invalid hex digit")
    };
    let (pairs, _) = compact.as_chunks::<2>();
    pairs
        .iter()
        .map(|&[high, low]| -> Result<u8, &'static str> { Ok((digit(high)? << 4) | digit(low)?) })
        .collect()
}

/// Which modules of an `EtherCAT` bus truST can use, in a sentence.
pub const ETHERCAT_MODULES: &str =
    "truST knows the coupler EK1100 and the digital terminals EL1… and EL2…";

/// What the module `model` of an `EtherCAT` bus is; `None` for one that truST cannot use.
#[must_use]
pub fn ethercat_module_kind(model: &str) -> Option<EthercatModuleKind> {
    module_kind(&model.trim().to_ascii_uppercase())
}

fn module_kind(model: &str) -> Option<EthercatModuleKind> {
    if model.eq_ignore_ascii_case("EK1100") {
        return Some(EthercatModuleKind::Coupler);
    }
    if model.starts_with("EL1") {
        return Some(EthercatModuleKind::DigitalInput);
    }
    if model.starts_with("EL2") {
        return Some(EthercatModuleKind::DigitalOutput);
    }
    None
}

fn default_channels_for_kind(kind: EthercatModuleKind) -> u16 {
    match kind {
        EthercatModuleKind::Coupler => 1,
        EthercatModuleKind::DigitalInput | EthercatModuleKind::DigitalOutput => 8,
    }
}

fn default_modules() -> Vec<EthercatModuleToml> {
    vec![
        EthercatModuleToml {
            model: "EK1100".to_string(),
            slot: Some(0),
            channels: Some(1),
        },
        EthercatModuleToml {
            model: "EL1008".to_string(),
            slot: Some(1),
            channels: Some(8),
        },
        EthercatModuleToml {
            model: "EL2008".to_string(),
            slot: Some(2),
            channels: Some(8),
        },
    ]
}
