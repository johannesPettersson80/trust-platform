//! ADS cache application at a compiled program's variables at the boundaries of its scan
//! (specification 44 §13.3).
use super::*;

impl AdsConnectionBridge {
    /// Applies the cached samples and the qualities of all points at the protocol-input boundary,
    /// after the drivers read the inputs. A rejected destination updates the point's quality and
    /// leaves the program executable.
    pub(crate) fn apply_inputs_compiled(
        &mut self,
        variables: &mut (impl GlobalPort + ?Sized),
        now_ms: u64,
    ) -> Result<(), AdsBridgeError> {
        self.apply_inputs_with(now_ms, variables)
    }

    /// Captures the program's values after its scan: a value that changed waits for the worker
    /// (specification 11, "Points that are read and written").
    pub(crate) fn capture_outputs_compiled(
        &mut self,
        variables: &mut (impl GlobalPort + ?Sized),
        now_ms: u64,
    ) -> Result<(), AdsBridgeError> {
        self.capture_outputs_through(variables, now_ms)
    }

    fn capture_outputs_through(
        &mut self,
        port: &mut (impl GlobalPort + ?Sized),
        now_ms: u64,
    ) -> Result<(), AdsBridgeError> {
        for binding in self
            .bindings
            .iter()
            .filter(|binding| point_writes(binding.point.access))
        {
            let value = match port.read(&binding.target) {
                Ok(value) => value,
                Err(error) => {
                    self.shared.set_quality(
                        binding.point.point_name.as_str(),
                        PointQuality::error(
                            now_ms,
                            format!(
                                "failed to read ADS output '{}': {} ({})",
                                binding.point.point_name,
                                error,
                                error.stable_code()
                            ),
                        ),
                    );
                    propagate_execution_error(error)?;
                    continue;
                }
            };
            queue_output(&self.shared, &mut self.seen, binding, value, now_ms);
        }
        self.shared.program_scanned();
        Ok(())
    }
}

// Point rejection leaves the PLC executable. Exhaustion of the cycle's work,
// allocation or physical deadline belongs to the enclosing resource fault owner.
pub(super) fn propagate_execution_error(error: RuntimeError) -> Result<(), AdsBridgeError> {
    match error {
        RuntimeError::ExecutionTimeout
        | RuntimeError::ExecutionLimit { .. }
        | RuntimeError::WatchdogTimeout => Err(AdsBridgeError::execution(error)),
        _ => Ok(()),
    }
}

fn queue_output(
    shared: &AdsSharedCache,
    seen: &mut LastSeen<Value>,
    binding: &AdsBinding,
    value: Value,
    now_ms: u64,
) {
    let name = binding.point.point_name.as_str();
    let output = binding.device_value(value);
    let unchanged = if binding.is_shared() {
        !seen.changed(name, &output)
    } else {
        seen.holds(name, &output)
    };
    match &output {
        None => shared.reject_write(
            name,
            now_ms,
            format!("ADS output '{name}' contains a non-finite REAL/LREAL value"),
        ),
        Some(_) if unchanged => return,
        Some(value) => {
            shared.queue_write(name.to_owned(), value.clone());
        }
    }
    seen.note(name, output);
}

#[cfg(test)]
mod tests {
    use super::*;
    use trust_ads_core::{PointAccess, UpdateMode};

    fn binding(access: PointAccess) -> AdsBinding {
        AdsBinding {
            point: AdsPointConfig {
                point_name: "point".into(),
                address: crate::ads::AdsPointAddress::Symbol("Remote.Value".into()),
                data_type: AdsDataTypeDescriptor::scalar("INT", IecDataType::Int),
                access,
                mode: UpdateMode::Poll,
                notification_mode: crate::ads::AdsNotificationMode::OnChange,
                allow_retain_read: false,
            },
            enumeration: None,
            target: BoundGlobal("probe_depth".into()),
            shape: TypeShape::Elementary(type_kind::INT),
            quality_target: None,
            retain: false,
        }
    }

    /// A boundary whose every access fails with its error.
    struct Refusing(RuntimeError);

    impl GlobalPort for Refusing {
        fn read(&mut self, _target: &BoundGlobal) -> Result<Value, RuntimeError> {
            Err(self.0.clone())
        }

        fn write(&mut self, _target: &BoundGlobal, _value: Value) -> Result<(), RuntimeError> {
            Err(self.0.clone())
        }
    }

    /// A boundary over the program's one INT global, `probe_depth`.
    struct OneGlobal(Value, Option<(i64, i64)>);

    impl GlobalPort for OneGlobal {
        fn read(&mut self, _target: &BoundGlobal) -> Result<Value, RuntimeError> {
            Ok(self.0.clone())
        }

        fn write(&mut self, _target: &BoundGlobal, value: Value) -> Result<(), RuntimeError> {
            self.0 = value;
            Ok(())
        }

        fn subrange(&self, _: &BoundGlobal) -> Option<(i64, i64)> {
            self.1
        }
    }

    /// A change of subrange bounds starts a shared point afresh even with the same base type.
    /// Comparing only INT would leave 300 waiting, and noting the first scan would lose the tool's 7.
    #[test]
    fn a_narrower_subrange_discards_only_the_old_command() {
        let mut point = binding(PointAccess::ReadWrite);
        point.shape = TypeShape::Subrange(type_kind::INT);
        let mut bridge = AdsConnectionBridge::new(vec![point.clone()]).expect("the point");
        let mut port = OneGlobal(Value::Int(5), Some((0, 500)));
        bridge.program_started(&mut port);
        port.0 = Value::Int(300);
        bridge.capture_outputs_compiled(&mut port, 1).expect("300");
        bridge.rebind(vec![point.clone()]);
        bridge.note_starting_values(&mut port);
        assert_eq!(bridge.pending_write("point"), Some(Value::Int(300)));
        let mut changed = OneGlobal(Value::Int(5), Some((0, 100)));
        bridge.rebind(vec![point]);
        bridge.note_starting_values(&mut changed);
        assert_eq!(bridge.pending_write("point"), None);
        changed.0 = Value::Int(7);
        bridge.capture_outputs_compiled(&mut changed, 2).expect("7");
        assert_eq!(bridge.pending_write("point"), Some(Value::Int(7)));
    }

    #[test]
    fn input_cycle_limit_keeps_its_structured_cause_and_point_diagnostic() {
        let mut bridge = AdsConnectionBridge::new(vec![binding(PointAccess::Read)]).unwrap();
        bridge
            .shared
            .take_reading("point", Some(Value::Int(2)), PointQuality::good(10));
        let cause = RuntimeError::ExecutionLimit {
            kind: trust_runtime_core::error::ExecutionLimitKind::Work,
            used: 10,
            requested: 1,
            limit: 10,
        };
        let error = bridge
            .apply_inputs_with(10, &mut Refusing(cause.clone()))
            .unwrap_err();
        assert_eq!(error.execution_cause(), Some(&cause));
        assert_eq!(
            std::error::Error::source(&error)
                .unwrap()
                .downcast_ref::<RuntimeError>(),
            Some(&cause)
        );
        let quality = bridge.status("point").unwrap().quality;
        assert_eq!(quality.state, QualityState::Error);
        assert!(format!("{quality:?}").contains("runtime_execution_timeout"));
    }

    #[test]
    fn capture_keeps_the_read_baseline_and_the_write_generation_of_a_duplicate() {
        let mut bridge = AdsConnectionBridge::new(vec![binding(PointAccess::ReadWrite)]).unwrap();
        bridge
            .shared
            .take_reading("point", Some(Value::Int(2)), PointQuality::good(10));
        let mut port = OneGlobal(Value::Int(1), None);
        bridge.apply_inputs_with(10, &mut port).unwrap();
        bridge.capture_outputs_through(&mut port, 10).unwrap();
        assert!(
            bridge.pending_write("point").is_none(),
            "read/write input establishes the unchanged output baseline"
        );
        port.0 = Value::Int(4);
        bridge.capture_outputs_through(&mut port, 10).unwrap();
        let first = bridge.shared.pending_write_batch().0["point"].generation;
        bridge.capture_outputs_through(&mut port, 10).unwrap();
        assert_eq!(
            bridge.shared.pending_write_batch().0["point"].generation,
            first
        );
        assert_eq!(bridge.pending_write("point"), Some(Value::Int(4)));
    }
}
