use crate::config::OpenOtTelemetryConfig;
use crate::error::RuntimeError;

#[cfg(unix)]
mod imp {
    use super::*;
    use crate::config::{OpenOtTelemetryFenceMode, OpenOtTelemetrySource};
    use crate::value::Value;
    use open_ot_carriage::registry::{EVENT_HEARTBEAT, SYSTEM_SOURCE_ID};
    use open_ot_carriage::wire::{validate_record, Record, CRC_LEN, HEADER_LEN};
    use open_ot_shm::{FenceMode, SharedRecordPublisher};
    use smol_str::SmolStr;
    use std::path::Path;
    use trust_runtime_core::native::variables::CompiledVariables;

    const ST_SCAN_RECORD_CAPACITY: usize = 1024;
    const ST_SCAN_RECORD_DESCRIPTOR_COUNT: usize = 17;

    #[derive(Debug)]
    pub(crate) struct OpenOtTelemetrySubsystem {
        publisher: Option<SharedRecordPublisher>,
        source: OpenOtTelemetrySource,
        st_fb_producers: Vec<StFbProducerState>,
        /// The alarm service's run (its start time in ms) and its last record's number
        /// (specification 40, §5.2).
        alarm_run_id: u64,
        alarm_seq: u64,
    }

    impl Default for OpenOtTelemetrySubsystem {
        fn default() -> Self {
            Self {
                publisher: None,
                source: OpenOtTelemetrySource::Heartbeat,
                st_fb_producers: Vec::new(),
                alarm_run_id: start_ms(),
                alarm_seq: 0,
            }
        }
    }

    impl OpenOtTelemetrySubsystem {
        /// The subsystem before it is configured: no publisher.
        pub(crate) fn new() -> Self {
            Self::default()
        }
    }

    /// Milliseconds since the Unix epoch, the alarm service's run identity.
    fn start_ms() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
            .unwrap_or_default()
    }

    #[derive(Debug, Clone)]
    struct StFbProducerState {
        path: SmolStr,
        previous_published_record_count: u64,
        previous_dropped_lifecycle_count: u64,
        previous_dropped_command_count: u64,
    }

    impl StFbProducerState {
        fn new(path: SmolStr) -> Self {
            Self {
                path,
                previous_published_record_count: 0,
                previous_dropped_lifecycle_count: 0,
                previous_dropped_command_count: 0,
            }
        }

        fn reset(&mut self) {
            self.previous_published_record_count = 0;
            self.previous_dropped_lifecycle_count = 0;
            self.previous_dropped_command_count = 0;
        }
    }

    impl OpenOtTelemetrySubsystem {
        pub(crate) fn configure(
            &mut self,
            config: &OpenOtTelemetryConfig,
            bundle_root: Option<&Path>,
        ) -> Result<(), RuntimeError> {
            if !config.enabled {
                self.publisher = None;
                self.source = OpenOtTelemetrySource::Heartbeat;
                self.st_fb_producers.clear();
                return Ok(());
            }
            validate_config(config)?;
            let path = resolve_path(&config.path, bundle_root);
            let publisher =
                SharedRecordPublisher::create_with_mode(&path, config.capacity, fence_mode(config))
                    .map_err(|err| telemetry_error("create", err))?;
            self.publisher = Some(publisher);
            self.source = config.source;
            self.st_fb_producers = configured_producer_instances(config)
                .into_iter()
                .map(StFbProducerState::new)
                .collect();
            Ok(())
        }

        /// [`Self::publish`] for a compiled program, whose producers' outputs are read by their
        /// full names through its symbol table (specification 44 §13.3).
        pub(crate) fn publish_compiled(
            &mut self,
            cycle_counter: u64,
            program: &dyn CompiledVariables,
        ) -> Result<(), RuntimeError> {
            match self.source {
                OpenOtTelemetrySource::Heartbeat => self.publish_heartbeat(cycle_counter),
                OpenOtTelemetrySource::StFb => {
                    self.publish_st_fb(&|path| read_compiled_st_fb_outputs(program, path))
                }
            }
        }

        pub(crate) fn reset_scan_state(&mut self) {
            for producer in &mut self.st_fb_producers {
                producer.reset();
            }
        }

        /// Publishes the alarm service's records (specification 40, §5.2). A record the ring
        /// refuses is logged; the alarm list and the in-memory records keep it.
        pub(crate) fn publish_alarm_records(&mut self, records: &[crate::hmi::alarms::AlarmEvent]) {
            let Some(publisher) = self.publisher.as_mut() else {
                return;
            };
            for event in records {
                let Some(record) = super::super::openot_alarm_records::alarm_record(
                    event,
                    self.alarm_run_id,
                    self.alarm_seq + 1,
                ) else {
                    continue;
                };
                self.alarm_seq += 1;
                if let Err(error) = publisher.append_record(&record) {
                    tracing::warn!("an alarm record did not reach the OpenOT ring: {error:?}");
                }
            }
        }

        fn publish_heartbeat(&mut self, cycle_counter: u64) -> Result<(), RuntimeError> {
            let Some(publisher) = self.publisher.as_mut() else {
                return Ok(());
            };
            let record = Record::new(
                cycle_counter,
                1,
                cycle_counter,
                SYSTEM_SOURCE_ID,
                EVENT_HEARTBEAT,
            );
            publisher
                .append_record(&record)
                .map_err(|err| telemetry_error("publish heartbeat", err))
        }

        /// Publishes the new records of each producer, whose outputs `read` reads by its path.
        fn publish_st_fb(
            &mut self,
            read: &dyn Fn(&str) -> Result<StFbProducerSnapshot, RuntimeError>,
        ) -> Result<(), RuntimeError> {
            let Some(_) = self.publisher.as_ref() else {
                return Ok(());
            };
            if self.st_fb_producers.is_empty() {
                return Err(telemetry_message(
                    "st-fb source requires runtime.openot.producer_instance(s) to be configured",
                ));
            }
            let publisher_capacity = self
                .publisher
                .as_ref()
                .expect("publisher checked above")
                .capacity();
            let mut prepared = Vec::<PreparedStFbRecords>::new();
            for (index, producer) in self.st_fb_producers.iter_mut().enumerate() {
                let snapshot = read(producer.path.as_str())?;
                if let Some(records) =
                    prepare_st_fb_records(index, producer, &snapshot, publisher_capacity)?
                {
                    prepared.push(records);
                }
            }
            let publisher = self.publisher.as_mut().expect("publisher checked above");
            for batch in prepared {
                for encoded in &batch.records {
                    publisher
                        .append_encoded(encoded)
                        .map_err(|err| telemetry_error("publish st-fb record", err))?;
                }
                self.st_fb_producers[batch.producer_index].previous_published_record_count =
                    batch.published_record_count;
            }
            Ok(())
        }
    }

    fn validate_config(config: &OpenOtTelemetryConfig) -> Result<(), RuntimeError> {
        if config.path.as_os_str().is_empty() {
            return Err(RuntimeError::InvalidConfig(
                "runtime.openot.path must not be empty when runtime.openot.enabled=true".into(),
            ));
        }
        if config.capacity == 0 {
            return Err(RuntimeError::InvalidConfig(
                "runtime.openot.capacity must be >= 1".into(),
            ));
        }
        // A ring whose header cannot record its size is never created (specification 27 §12.4).
        if u32::try_from(config.capacity).is_err() {
            return Err(RuntimeError::InvalidConfig(
                "runtime.openot.capacity must be <= 4294967295".into(),
            ));
        }
        if config.fence_mode == OpenOtTelemetryFenceMode::Unfenced
            && !config.allow_unfenced_for_proof
        {
            return Err(RuntimeError::InvalidConfig(
                "runtime.openot.fence_mode='unfenced' requires runtime.openot.allow_unfenced_for_proof=true"
                    .into(),
            ));
        }
        match config.source {
            OpenOtTelemetrySource::Heartbeat => {
                if !configured_producer_instances(config).is_empty() {
                    return Err(RuntimeError::InvalidConfig(
                        "runtime.openot.producer_instance(s) are only valid when runtime.openot.source='st-fb'"
                            .into(),
                    ));
                }
            }
            OpenOtTelemetrySource::StFb => {
                let producer_instances = configured_producer_instances(config);
                if producer_instances.is_empty() {
                    return Err(RuntimeError::InvalidConfig(
                        "runtime.openot.producer_instance or runtime.openot.producer_instances is required when runtime.openot.source='st-fb'"
                            .into(),
                    ));
                }
                let mut seen = std::collections::BTreeSet::<SmolStr>::new();
                for path in producer_instances {
                    if !seen.insert(path.clone()) {
                        return Err(RuntimeError::InvalidConfig(
                            format!(
                                "runtime.openot.producer_instances contains duplicate path '{path}'"
                            )
                            .into(),
                        ));
                    }
                    if !is_qualified_producer_path(&path) {
                        return Err(RuntimeError::InvalidConfig(
                            "runtime.openot.producer_instance(s) must be qualified paths like 'Main.Producer'"
                                .into(),
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    fn configured_producer_instances(config: &OpenOtTelemetryConfig) -> Vec<SmolStr> {
        if config.producer_instances.is_empty() {
            config.producer_instance.iter().cloned().collect()
        } else {
            config.producer_instances.clone()
        }
    }

    #[derive(Debug)]
    struct PreparedStFbRecords {
        producer_index: usize,
        published_record_count: u64,
        records: Vec<Vec<u8>>,
    }

    fn prepare_st_fb_records(
        producer_index: usize,
        state: &mut StFbProducerState,
        snapshot: &StFbProducerSnapshot,
        publisher_capacity: usize,
    ) -> Result<Option<PreparedStFbRecords>, RuntimeError> {
        let path = state.path.as_str();
        let delta = snapshot
            .published_record_count
            .checked_sub(state.previous_published_record_count)
            .ok_or_else(|| {
                telemetry_message(format!(
                    "producer '{path}' PublishedRecordCount moved backwards from {} to {}",
                    state.previous_published_record_count, snapshot.published_record_count
                ))
            })?;
        let dropped_lifecycle_delta = snapshot
            .dropped_lifecycle_count
            .checked_sub(state.previous_dropped_lifecycle_count)
            .ok_or_else(|| {
                telemetry_message(format!(
                    "producer '{path}' DroppedLifecycleCount moved backwards from {} to {}",
                    state.previous_dropped_lifecycle_count, snapshot.dropped_lifecycle_count
                ))
            })?;
        if dropped_lifecycle_delta > 0 {
            state.previous_dropped_lifecycle_count = snapshot.dropped_lifecycle_count;
            return Err(telemetry_message(format!(
                "producer '{path}' dropped {dropped_lifecycle_delta} OpenOT lifecycle command(s); LastLifecycleError {}",
                snapshot.last_lifecycle_error
            )));
        }
        let dropped_command_delta = snapshot
            .dropped_command_count
            .checked_sub(state.previous_dropped_command_count)
            .ok_or_else(|| {
                telemetry_message(format!(
                    "producer '{path}' DroppedCommandCount moved backwards from {} to {}",
                    state.previous_dropped_command_count, snapshot.dropped_command_count
                ))
            })?;
        if dropped_command_delta > 0 {
            state.previous_dropped_command_count = snapshot.dropped_command_count;
            return Err(telemetry_message(format!(
                "producer '{path}' dropped {dropped_command_delta} OpenOT command(s); LastCommandError {}",
                snapshot.last_command_error
            )));
        }

        if delta == 0 {
            return Ok(None);
        }

        let scan_record_count =
            u64::try_from(snapshot.scan_record_count).expect("UINT count fits u64");
        if delta != scan_record_count {
            return Err(telemetry_message(format!(
                "producer '{path}' delta {delta} != ScanRecordCount {}",
                snapshot.scan_record_count
            )));
        }

        let records = validate_scan_record_descriptors(path, snapshot, publisher_capacity)?
            .into_iter()
            .map(<[u8]>::to_vec)
            .collect();
        Ok(Some(PreparedStFbRecords {
            producer_index,
            published_record_count: snapshot.published_record_count,
            records,
        }))
    }

    fn is_qualified_producer_path(path: &str) -> bool {
        let mut parts = path.split('.');
        let Some(program) = parts.next() else {
            return false;
        };
        let Some(instance) = parts.next() else {
            return false;
        };
        parts.next().is_none()
            && !program.trim().is_empty()
            && !instance.trim().is_empty()
            && program == program.trim()
            && instance == instance.trim()
    }

    fn resolve_path(path: &Path, bundle_root: Option<&Path>) -> std::path::PathBuf {
        if path.is_relative() {
            bundle_root.unwrap_or_else(|| Path::new(".")).join(path)
        } else {
            path.to_path_buf()
        }
    }

    fn fence_mode(config: &OpenOtTelemetryConfig) -> FenceMode {
        match config.fence_mode {
            OpenOtTelemetryFenceMode::Fenced => FenceMode::Fenced,
            OpenOtTelemetryFenceMode::Unfenced => FenceMode::Unfenced,
        }
    }

    fn telemetry_error(action: &str, err: impl std::fmt::Debug) -> RuntimeError {
        RuntimeError::IoTransport(SmolStr::new(format!(
            "OpenOT telemetry {action} failed: {err:?}"
        )))
    }

    fn telemetry_message(message: impl Into<String>) -> RuntimeError {
        RuntimeError::IoTransport(SmolStr::new(format!("OpenOT telemetry {}", message.into())))
    }

    #[derive(Debug)]
    struct StFbProducerSnapshot {
        published_record_count: u64,
        scan_records: [u8; ST_SCAN_RECORD_CAPACITY],
        scan_record_offsets: [usize; ST_SCAN_RECORD_DESCRIPTOR_COUNT],
        scan_record_lengths: [usize; ST_SCAN_RECORD_DESCRIPTOR_COUNT],
        scan_record_count: usize,
        dropped_lifecycle_count: u64,
        last_lifecycle_error: usize,
        dropped_command_count: u64,
        last_command_error: usize,
    }

    /// The program and the producer instance of the qualified producer `path`.
    fn producer_parts(path: &str) -> Result<(&str, &str), RuntimeError> {
        let (program, producer) = path.split_once('.').ok_or_else(|| {
            telemetry_message(format!(
                "producer_instance '{path}' must be a qualified path like 'Main.Producer'"
            ))
        })?;
        if program.is_empty() || producer.is_empty() || producer.contains('.') {
            return Err(telemetry_message(format!(
                "producer_instance '{path}' must be a qualified path like 'Main.Producer'"
            )));
        }
        Ok((program, producer))
    }

    /// The outputs of a compiled program's producer at `path`, each output read by its full name
    /// (`Main.Producer.ScanRecordCount`) through the program's symbol table.
    fn read_compiled_st_fb_outputs(
        program: &dyn CompiledVariables,
        path: &str,
    ) -> Result<StFbProducerSnapshot, RuntimeError> {
        producer_parts(path)?;
        producer_snapshot(path, &|field| {
            program.read_named(format!("{path}.{field}").as_str()).ok()
        })
    }

    /// The outputs of the producer at `path`, each read by `field`.
    fn producer_snapshot(
        path: &str,
        field: &dyn Fn(&str) -> Option<Value>,
    ) -> Result<StFbProducerSnapshot, RuntimeError> {
        Ok(StFbProducerSnapshot {
            published_record_count: read_ulint_field(field, path, "PublishedRecordCount")?,
            scan_records: read_byte_array_field::<ST_SCAN_RECORD_CAPACITY>(
                field,
                path,
                "ScanRecords",
                (0, 1023),
                "ARRAY[0..1023] OF BYTE",
            )?,
            scan_record_offsets: read_uint_array_field::<ST_SCAN_RECORD_DESCRIPTOR_COUNT>(
                field,
                path,
                "ScanRecordOffsets",
                (0, 16),
                "ARRAY[0..16] OF UINT",
            )?,
            scan_record_lengths: read_uint_array_field::<ST_SCAN_RECORD_DESCRIPTOR_COUNT>(
                field,
                path,
                "ScanRecordLengths",
                (0, 16),
                "ARRAY[0..16] OF UINT",
            )?,
            scan_record_count: read_uint_field(field, path, "ScanRecordCount")?,
            dropped_lifecycle_count: read_ulint_field(field, path, "DroppedLifecycleCount")?,
            last_lifecycle_error: read_uint_field(field, path, "LastLifecycleError")?,
            dropped_command_count: read_ulint_field(field, path, "DroppedCommandCount")?,
            last_command_error: read_uint_field(field, path, "LastCommandError")?,
        })
    }

    fn read_ulint_field(
        read: &dyn Fn(&str) -> Option<Value>,
        path: &str,
        field: &str,
    ) -> Result<u64, RuntimeError> {
        match read(field).as_ref() {
            Some(Value::ULInt(value)) => Ok(*value),
            Some(other) => Err(telemetry_message(format!(
                "producer '{path}' field '{field}' expected ULINT, got {}",
                value_type_name(other)
            ))),
            None => Err(telemetry_message(format!(
                "producer '{path}' field '{field}' was not found"
            ))),
        }
    }

    fn read_uint_field(
        read: &dyn Fn(&str) -> Option<Value>,
        path: &str,
        field: &str,
    ) -> Result<usize, RuntimeError> {
        match read(field).as_ref() {
            Some(Value::UInt(value)) => Ok(usize::from(*value)),
            Some(other) => Err(telemetry_message(format!(
                "producer '{path}' field '{field}' expected UINT, got {}",
                value_type_name(other)
            ))),
            None => Err(telemetry_message(format!(
                "producer '{path}' field '{field}' was not found"
            ))),
        }
    }

    fn read_byte_array_field<const N: usize>(
        read: &dyn Fn(&str) -> Option<Value>,
        path: &str,
        field: &str,
        dimensions: (i64, i64),
        expected_type: &str,
    ) -> Result<[u8; N], RuntimeError> {
        let value = read(field).ok_or_else(|| {
            telemetry_message(format!("producer '{path}' field '{field}' was not found"))
        })?;
        let Value::Array(array) = &value else {
            return Err(telemetry_message(format!(
                "producer '{path}' field '{field}' expected {expected_type}, got {}",
                value_type_name(&value)
            )));
        };
        if array.dimensions() != [dimensions] || array.elements().len() != N {
            return Err(telemetry_message(format!(
                "producer '{path}' field '{field}' expected {expected_type}, got dimensions {:?} with {} elements",
                array.dimensions(),
                array.elements().len()
            )));
        }

        let mut bytes = [0u8; N];
        for (index, value) in array.elements().iter().enumerate() {
            let Value::Byte(byte) = value else {
                return Err(telemetry_message(format!(
                    "producer '{path}' field '{field}[{index}]' expected BYTE, got {}",
                    value_type_name(value)
                )));
            };
            bytes[index] = *byte;
        }
        Ok(bytes)
    }

    fn read_uint_array_field<const N: usize>(
        read: &dyn Fn(&str) -> Option<Value>,
        path: &str,
        field: &str,
        dimensions: (i64, i64),
        expected_type: &str,
    ) -> Result<[usize; N], RuntimeError> {
        let value = read(field).ok_or_else(|| {
            telemetry_message(format!("producer '{path}' field '{field}' was not found"))
        })?;
        let Value::Array(array) = &value else {
            return Err(telemetry_message(format!(
                "producer '{path}' field '{field}' expected {expected_type}, got {}",
                value_type_name(&value)
            )));
        };
        if array.dimensions() != [dimensions] || array.elements().len() != N {
            return Err(telemetry_message(format!(
                "producer '{path}' field '{field}' expected {expected_type}, got dimensions {:?} with {} elements",
                array.dimensions(),
                array.elements().len()
            )));
        }

        let mut values = [0usize; N];
        for (index, value) in array.elements().iter().enumerate() {
            let Value::UInt(uint) = value else {
                return Err(telemetry_message(format!(
                    "producer '{path}' field '{field}[{index}]' expected UINT, got {}",
                    value_type_name(value)
                )));
            };
            values[index] = usize::from(*uint);
        }
        Ok(values)
    }

    fn validate_scan_record_descriptors<'a>(
        path: &str,
        snapshot: &'a StFbProducerSnapshot,
        publisher_capacity: usize,
    ) -> Result<Vec<&'a [u8]>, RuntimeError> {
        if snapshot.scan_record_count > ST_SCAN_RECORD_DESCRIPTOR_COUNT {
            return Err(telemetry_message(format!(
                "producer '{path}' ScanRecordCount {} exceeds descriptor capacity {ST_SCAN_RECORD_DESCRIPTOR_COUNT}",
                snapshot.scan_record_count
            )));
        }

        let mut records = Vec::with_capacity(snapshot.scan_record_count);
        for index in 0..snapshot.scan_record_count {
            let offset = snapshot.scan_record_offsets[index];
            let len = snapshot.scan_record_lengths[index];
            if len < HEADER_LEN + CRC_LEN {
                return Err(telemetry_message(format!(
                    "producer '{path}' ScanRecordLengths[{index}]={len} is shorter than minimum record length {}",
                    HEADER_LEN + CRC_LEN
                )));
            }
            let end = offset.checked_add(len).ok_or_else(|| {
                telemetry_message(format!(
                    "producer '{path}' ScanRecordOffsets[{index}]={offset} plus length {len} overflows"
                ))
            })?;
            if end > ST_SCAN_RECORD_CAPACITY {
                return Err(telemetry_message(format!(
                    "producer '{path}' ScanRecords descriptor {index} window [{offset}..{end}) exceeds capacity {ST_SCAN_RECORD_CAPACITY}"
                )));
            }
            if len > publisher_capacity {
                return Err(telemetry_message(format!(
                    "producer '{path}' ScanRecordLengths[{index}]={len} exceeds telemetry ring capacity {publisher_capacity}"
                )));
            }

            let record = &snapshot.scan_records[offset..end];
            let consumed = validate_record(record).map_err(|err| {
                telemetry_message(format!(
                    "producer '{path}' ScanRecords descriptor {index} is not a valid OpenOT record: {err:?}"
                ))
            })?;
            if consumed != len {
                return Err(telemetry_message(format!(
                    "producer '{path}' ScanRecords descriptor {index} declared length {consumed} != descriptor length {len}"
                )));
            }
            records.push(record);
        }
        Ok(records)
    }

    fn value_type_name(value: &Value) -> &'static str {
        match value {
            Value::Bool(_) => "BOOL",
            Value::SInt(_) => "SINT",
            Value::Int(_) => "INT",
            Value::DInt(_) => "DINT",
            Value::LInt(_) => "LINT",
            Value::USInt(_) => "USINT",
            Value::UInt(_) => "UINT",
            Value::UDInt(_) => "UDINT",
            Value::ULInt(_) => "ULINT",
            Value::Real(_) => "REAL",
            Value::LReal(_) => "LREAL",
            Value::Byte(_) => "BYTE",
            Value::Word(_) => "WORD",
            Value::DWord(_) => "DWORD",
            Value::LWord(_) => "LWORD",
            Value::Time(_) => "TIME",
            Value::LTime(_) => "LTIME",
            Value::Date(_) => "DATE",
            Value::LDate(_) => "LDATE",
            Value::Tod(_) => "TOD",
            Value::LTod(_) => "LTOD",
            Value::Dt(_) => "DT",
            Value::Ldt(_) => "LDT",
            Value::String(_) => "STRING",
            Value::WString(_) => "WSTRING",
            Value::Char(_) => "CHAR",
            Value::WChar(_) => "WCHAR",
            Value::Array(_) => "ARRAY",
            Value::Struct(_) => "STRUCT",
            Value::Enum(_) => "ENUM",
            Value::Reference(_) => "REFERENCE",
            Value::Instance(_) => "INSTANCE",
            Value::Null => "NULL",
        }
    }

    /// Specification 44 §13.3 with the OpenOT telemetry: a compiled program's producer
    /// `Main.Producer` is read output by output by its full name. With 3 records published, the
    /// records' bytes, offsets and lengths, the counts and the errors are read as an interpreted
    /// program's are; a producer the program does not hold is refused naming its first output.
    /// Catches outputs read under another name, and a missing producer read as zeros.
    #[cfg(test)]
    mod compiled_tests {
        use std::collections::BTreeMap;

        use super::*;
        use crate::runtime::NamedGlobals;
        use crate::value::ArrayValue;

        #[test]
        fn a_compiled_programs_producer_is_read_by_its_full_names() {
            let records = Value::Array(Box::new(ArrayValue::from_canonical_parts(
                (0..1024_u32)
                    .map(|index| Value::Byte(u8::try_from(index % 256).unwrap_or(0)))
                    .collect(),
                vec![(0, 1023)],
            )));
            let uints = |first: u16| {
                Value::Array(Box::new(ArrayValue::from_canonical_parts(
                    (0..17_u16)
                        .map(|index| Value::UInt(first + index))
                        .collect(),
                    vec![(0, 16)],
                )))
            };
            let globals = NamedGlobals(BTreeMap::from([
                ("Main.Producer.PublishedRecordCount", Value::ULInt(3)),
                ("Main.Producer.ScanRecords", records),
                ("Main.Producer.ScanRecordOffsets", uints(0)),
                ("Main.Producer.ScanRecordLengths", uints(10)),
                ("Main.Producer.ScanRecordCount", Value::UInt(3)),
                ("Main.Producer.DroppedLifecycleCount", Value::ULInt(0)),
                ("Main.Producer.LastLifecycleError", Value::UInt(0)),
                ("Main.Producer.DroppedCommandCount", Value::ULInt(1)),
                ("Main.Producer.LastCommandError", Value::UInt(7)),
            ]));

            let snapshot = read_compiled_st_fb_outputs(&globals, "Main.Producer")
                .expect("the producer's outputs");
            assert_eq!(snapshot.published_record_count, 3);
            assert_eq!(snapshot.scan_records[255], 255);
            assert_eq!(snapshot.scan_record_offsets[16], 16);
            assert_eq!(snapshot.scan_record_lengths[0], 10);
            assert_eq!(snapshot.scan_record_count, 3);
            assert_eq!(
                (snapshot.dropped_command_count, snapshot.last_command_error),
                (1, 7)
            );

            let missing = read_compiled_st_fb_outputs(&globals, "Main.Other")
                .expect_err("a producer the program does not hold");
            assert!(
                missing
                    .to_string()
                    .contains("field 'PublishedRecordCount' was not found"),
                "{missing}"
            );
        }
    }

    /// A ring whose header cannot record its size is never created (specification 27 §12.4): a size
    /// of 4,294,967,296 bytes, one more than the header's four bytes hold, is refused before the
    /// ring's file is made, also when the configuration comes from a caller of the runtime's library
    /// rather than from `runtime.toml`. Catches a ring made larger than its header records, which
    /// every reader refuses because the header's size differs from the ring's.
    #[cfg(all(test, target_pointer_width = "64"))]
    mod ring_size_tests {
        use super::*;

        #[test]
        fn a_ring_larger_than_its_header_records_is_never_created() {
            let path = trust_test_support::unique_temp_path("openot-ring-size.shm");
            let config = OpenOtTelemetryConfig {
                enabled: true,
                path: path.clone(),
                capacity: 4_294_967_296,
                ..OpenOtTelemetryConfig::default()
            };

            let result = OpenOtTelemetrySubsystem::new().configure(&config, None);
            let made = path.exists();
            let _ = std::fs::remove_file(&path);

            let error = result.expect_err("a ring larger than its header records");
            assert!(
                error
                    .to_string()
                    .contains("runtime.openot.capacity must be <= 4294967295"),
                "{error}"
            );
            assert!(!made, "the ring's file was made");
        }
    }
}

#[cfg(not(unix))]
mod imp {
    use super::*;
    use std::path::Path;

    #[derive(Debug, Default)]
    pub(crate) struct OpenOtTelemetrySubsystem;

    impl OpenOtTelemetrySubsystem {
        /// The subsystem where OpenOT telemetry is not available.
        pub(crate) fn new() -> Self {
            Self
        }

        pub(crate) fn configure(
            &mut self,
            config: &OpenOtTelemetryConfig,
            _bundle_root: Option<&Path>,
        ) -> Result<(), RuntimeError> {
            if config.enabled {
                return Err(RuntimeError::InvalidConfig(
                    "runtime.openot shared-memory telemetry is only supported on Unix targets"
                        .into(),
                ));
            }
            Ok(())
        }

        pub(crate) fn publish_compiled(
            &mut self,
            _cycle_counter: u64,
            _program: &dyn trust_runtime_core::native::variables::CompiledVariables,
        ) -> Result<(), RuntimeError> {
            Ok(())
        }

        pub(crate) fn reset_scan_state(&mut self) {}

        pub(crate) fn publish_alarm_records(
            &mut self,
            _records: &[crate::hmi::alarms::AlarmEvent],
        ) {
        }
    }
}

pub(super) use imp::OpenOtTelemetrySubsystem;
