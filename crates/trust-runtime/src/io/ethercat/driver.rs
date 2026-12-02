pub struct EthercatIoDriver {
    config: EthercatConfig,
    bus: Box<dyn EthercatBus>,
    /// The input path's health: the discovery, the input image's size and the reads' failures
    /// under `on_error`, each failure until the next read that completes within `timeout_ms`.
    input: IoDriverHealth,
    /// The output path's health, on which a safe-state handoff's confirmation depends
    /// (specification 11, safe-state handoff confirmation): the discovery, the output image's
    /// size and the writes' failures under `on_error`, each failure until the next write that
    /// completes within `timeout_ms`.
    output: IoDriverHealth,
    /// The cycle-time warning of the last read that completed within `timeout_ms`: telemetry,
    /// which degrades the reported health until a read within `cycle_warn_ms` ends it.
    slow_read: Option<SmolStr>,
    /// The cycle-time warning of the last write that completed within `timeout_ms`, as for reads.
    slow_write: Option<SmolStr>,
    discovered: bool,
    /// The discovered process image's mismatch with the configuration, once a discovery found
    /// one: it refuses every later read and write until the runtime builds the driver again
    /// (specification 11, the EtherCAT driver).
    layout_mismatch: Option<SmolStr>,
    discovery_message: SmolStr,
}

/// The two exchanges of the process image with the bus, each on its own path.
#[derive(Debug, Clone, Copy)]
enum Exchange {
    Read,
    Write,
}

impl Exchange {
    fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
        }
    }
}

impl EthercatIoDriver {
    pub fn from_params(value: &toml::Value) -> Result<Self, RuntimeError> {
        let config = EthercatConfig::from_params(value)?;
        let bus = open_bus(&config, EthercatBusState::Op)?;
        let pending = IoDriverHealth::Degraded {
            error: SmolStr::new("ethercat discovery pending"),
        };
        Ok(Self {
            config,
            bus,
            input: pending.clone(),
            output: pending,
            slow_read: None,
            slow_write: None,
            discovered: false,
            layout_mismatch: None,
            discovery_message: SmolStr::new("ethercat discovery pending"),
        })
    }

    pub fn validate_params(value: &toml::Value) -> Result<(), RuntimeError> {
        let _ = EthercatConfig::from_params(value)?;
        Ok(())
    }

    /// The bytes of the input image that the driver of `value` fills, from its parameters alone
    /// (specification 42, §5 item 4), as its `input_bytes` gives them once it runs.
    ///
    /// # Errors
    ///
    /// The refusal of parameters that the driver refuses.
    pub(crate) fn declared_input_bytes(
        value: &toml::Value,
    ) -> Result<Vec<std::ops::Range<usize>>, RuntimeError> {
        let config = EthercatConfig::from_params(value)?;
        Ok(crate::io::declared_inputs::ethercat(
            config.expected_input_bytes,
        ))
    }

    /// Discovers the chain at the first exchange. A chain whose process image differs in size
    /// from the configuration's refuses that exchange and every later one, a safe state's write
    /// among them, without a new discovery: running on would exchange the channels in another
    /// layout (specification 11, the EtherCAT driver).
    fn ensure_discovered(&mut self) -> Result<(), RuntimeError> {
        if let Some(mismatch) = &self.layout_mismatch {
            return Err(RuntimeError::IoAddress(mismatch.clone()));
        }
        if self.discovered {
            return Ok(());
        }
        let discovery = match self.bus.discover(&self.config) {
            Ok(discovery) => discovery,
            Err(err) => {
                let message = SmolStr::new(format!("ethercat discover: {err}"));
                self.set_paths(IoDriverHealth::Faulted {
                    error: message.clone(),
                });
                return Err(RuntimeError::IoTransport(message));
            }
        };
        let module_summary = discovery
            .subdevices
            .iter()
            .map(|subdevice| format!("{}@{}", subdevice.name, subdevice.slot))
            .collect::<Vec<_>>()
            .join(", ");
        self.discovery_message = SmolStr::new(format!(
            "ethercat discovered [{}] on adapter '{}' (I={}B O={}B)",
            module_summary, self.config.adapter, discovery.input_bytes, discovery.output_bytes
        ));
        self.discovered = true;
        if discovery.input_bytes != self.config.expected_input_bytes
            || discovery.output_bytes != self.config.expected_output_bytes
        {
            let message = SmolStr::new(format!(
                "{}; config expects I={}B O={}B",
                self.discovery_message,
                self.config.expected_input_bytes,
                self.config.expected_output_bytes
            ));
            self.layout_mismatch = Some(message.clone());
            self.set_paths(IoDriverHealth::Faulted {
                error: message.clone(),
            });
            return Err(RuntimeError::IoAddress(message));
        }
        self.set_paths(IoDriverHealth::Ok);
        Ok(())
    }

    /// The discovery's outcome concerns the whole chain, so both paths.
    fn set_paths(&mut self, health: IoDriverHealth) {
        self.input = health.clone();
        self.output = health;
    }

    fn path(&mut self, exchange: Exchange) -> &mut IoDriverHealth {
        match exchange {
            Exchange::Read => &mut self.input,
            Exchange::Write => &mut self.output,
        }
    }

    /// A failed exchange under `on_error`: `fault` faults its path and fails the call, `warn` and
    /// `ignore` degrade its path and let the scan go on.
    fn handle_io_error(
        &mut self,
        exchange: Exchange,
        err: RuntimeError,
    ) -> Result<(), RuntimeError> {
        let message = SmolStr::new(format!("ethercat {}: {err}", exchange.name()));
        let (health, result) = match self.config.on_error {
            IoDriverErrorPolicy::Fault => (
                IoDriverHealth::Faulted {
                    error: message.clone(),
                },
                Err(RuntimeError::IoTransport(message)),
            ),
            IoDriverErrorPolicy::Warn | IoDriverErrorPolicy::Ignore => {
                (IoDriverHealth::Degraded { error: message }, Ok(()))
            }
        };
        *self.path(exchange) = health;
        result
    }

    /// An exchange that the bus completed after `elapsed`. Past `timeout_ms` it failed, under
    /// `on_error`. Within it, it completed: it ends its path's failure, past `cycle_warn_ms` its
    /// cycle-time warning degrades the reported health as telemetry, and an exchange of its kind
    /// within `cycle_warn_ms` ends the warning (specification 11, the EtherCAT driver).
    fn enforce_timing(
        &mut self,
        exchange: Exchange,
        elapsed: StdDuration,
    ) -> Result<(), RuntimeError> {
        if elapsed > self.config.timeout {
            let err = RuntimeError::IoDriver(
                format!(
                    "ethercat {} timeout {:.3}ms exceeded {:.3}ms",
                    exchange.name(),
                    elapsed.as_secs_f64() * 1000.0,
                    self.config.timeout.as_secs_f64() * 1000.0
                )
                .into(),
            );
            return self.handle_io_error(exchange, err);
        }
        *self.path(exchange) = IoDriverHealth::Ok;
        let warning = (elapsed > self.config.cycle_warn).then(|| {
            SmolStr::new(format!(
                "ethercat {} cycle {:.3}ms exceeded {:.3}ms",
                exchange.name(),
                elapsed.as_secs_f64() * 1000.0,
                self.config.cycle_warn.as_secs_f64() * 1000.0
            ))
        });
        match exchange {
            Exchange::Read => self.slow_read = warning,
            Exchange::Write => self.slow_write = warning,
        }
        Ok(())
    }
}

impl IoDriver for EthercatIoDriver {
    fn read_inputs(&mut self, inputs: &mut [u8]) -> Result<(), RuntimeError> {
        self.ensure_discovered()?;
        if inputs.len() < self.config.expected_input_bytes {
            let message = SmolStr::new(format!(
                "input image too small: got {}B, expected at least {}B",
                inputs.len(),
                self.config.expected_input_bytes
            ));
            self.input = IoDriverHealth::Faulted {
                error: message.clone(),
            };
            return Err(RuntimeError::IoAddress(message));
        }
        let start = Instant::now();
        match self.bus.read_inputs(inputs.len()) {
            Ok(data) => {
                let copy_len = inputs.len().min(data.len());
                inputs[..copy_len].copy_from_slice(&data[..copy_len]);
                self.enforce_timing(Exchange::Read, start.elapsed())
            }
            Err(err) => self.handle_io_error(Exchange::Read, err),
        }
    }

    fn write_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError> {
        self.ensure_discovered()?;
        if outputs.len() < self.config.expected_output_bytes {
            let message = SmolStr::new(format!(
                "output image too small: got {}B, expected at least {}B",
                outputs.len(),
                self.config.expected_output_bytes
            ));
            self.output = IoDriverHealth::Faulted {
                error: message.clone(),
            };
            return Err(RuntimeError::IoAddress(message));
        }
        let start = Instant::now();
        match self.bus.write_outputs(outputs) {
            Ok(()) => self.enforce_timing(Exchange::Write, start.elapsed()),
            Err(err) => self.handle_io_error(Exchange::Write, err),
        }
    }

    /// The most severe of the two paths' health and their cycle-time warnings: the output path's
    /// on a tie, as for CAN, and a path's before a warning's.
    fn health(&self) -> IoDriverHealth {
        let warnings = [&self.slow_write, &self.slow_read]
            .into_iter()
            .flatten()
            .map(|error| IoDriverHealth::Degraded {
                error: error.clone(),
            });
        [self.output.clone(), self.input.clone()]
            .into_iter()
            .chain(warnings)
            .reduce(|worst, next| {
                if health_severity(&next) > health_severity(&worst) {
                    next
                } else {
                    worst
                }
            })
            .unwrap_or(IoDriverHealth::Ok)
    }

    /// The output path's health: a read's failure or warning concerns the inputs alone, and a
    /// write within `timeout_ms` completed its exchange, so neither leaves a safe-state handoff
    /// unconfirmed (specification 11, safe-state handoff confirmation).
    fn output_health(&self) -> IoDriverHealth {
        self.output.clone()
    }

    fn input_bytes(&self) -> Vec<std::ops::Range<usize>> {
        crate::io::declared_inputs::ethercat(self.config.expected_input_bytes)
    }

    fn detail(&self) -> Option<SmolStr> {
        // Before the discovery succeeds, both paths hold its failure.
        match (&self.input, self.discovered) {
            (IoDriverHealth::Faulted { error }, false) => Some(error.clone()),
            _ => Some(self.discovery_message.clone()),
        }
    }
}

fn build_bus(config: &EthercatConfig) -> Result<Box<dyn EthercatBus>, RuntimeError> {
    #[cfg(all(feature = "ethercat-wire", unix))]
    {
        match EthercrabBus::new(config) {
            Ok(bus) => Ok(Box::new(bus)),
            Err(error) => Ok(Box::new(UnavailableEthercrabBus::from_initial_error(
                config, error,
            ))),
        }
    }

    #[cfg(all(feature = "ethercat-wire", not(unix)))]
    {
        let _ = config;
        Err(RuntimeError::InvalidConfig(
            "ethercat hardware transport is only supported on unix targets in this build".into(),
        ))
    }

    #[cfg(not(feature = "ethercat-wire"))]
    {
        let _ = config;
        Err(RuntimeError::InvalidConfig(
            "io.params.adapter requires feature 'ethercat-wire' for hardware transport".into(),
        ))
    }
}

#[cfg(all(feature = "ethercat-wire", unix))]
struct UnavailableEthercrabBus {
    config: EthercatConfig,
    error: SmolStr,
}

#[cfg(all(feature = "ethercat-wire", unix))]
impl UnavailableEthercrabBus {
    fn from_initial_error(config: &EthercatConfig, error: RuntimeError) -> Self {
        Self {
            config: config.clone(),
            error: SmolStr::new(error.to_string()),
        }
    }

    fn unavailable(&self) -> RuntimeError {
        RuntimeError::IoDriver(
            format!(
                "ethercat hardware unavailable until driver rebuild for '{}': {}",
                self.config.adapter, self.error
            )
            .into(),
        )
    }
}

#[cfg(all(feature = "ethercat-wire", unix))]
impl EthercatBus for UnavailableEthercrabBus {
    fn discover(&mut self, _config: &EthercatConfig) -> Result<EthercatDiscovery, RuntimeError> {
        Err(self.unavailable())
    }

    fn read_inputs(&mut self, bytes: usize) -> Result<Vec<u8>, RuntimeError> {
        let _ = bytes;
        Err(self.unavailable())
    }

    fn write_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError> {
        let _ = outputs;
        Err(self.unavailable())
    }
}
