//! Admit a deployment against a device before any state exists (specification 34 §5.1.1,
//! DEPLOY-04, LOAD-07, LOAD-09; specification 44 §10.2, step 1).

use super::{
    identity, AdmissionRefusal, Capabilities, DeploymentRecord, LimitKind, NumericContract,
    ProgramVersion, RequestedLimits, SchedulingProfile, TimingEvidence,
};
use crate::components::{Component, Need};
use crate::error::RuntimeError;
use crate::native::signature::TrustedKey;

/// What a device runs and how much it admits (specification 34 COMPAT-02, §5.1.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceDescriptor {
    /// The program formats the device runs: [`ProgramVersion::NATIVE_IMAGE`], or none on a
    /// computer whose CPU no module targets (specification 44 §4.4).
    pub program_versions: &'static [ProgramVersion],
    /// The scheduling/I/O profiles the device runs.
    pub scheduling_profiles: &'static [SchedulingProfile],
    /// The numeric contracts the device implements.
    pub numeric_contracts: &'static [NumericContract],
    /// The strongest timing evidence the device has for an application.
    pub timing_evidence: TimingEvidence,
    /// The capabilities the platform supplies.
    pub capabilities: Capabilities,
    /// The components compiled into the runtime, each at its version of this release (Appendix H.3;
    /// specification 52 RC-41): what `capabilities` reports and what a program's needs are checked
    /// against.
    pub components: &'static [Component],
    /// Whether the device runs from the record's configuration (sections 7, 8 and 10), as one without
    /// an operating system does: admission then checks what that configuration needs. A computer reads
    /// its project's files, whose needs it checks as it loads them ([`admit_needs`]).
    pub configured_by_record: bool,
    /// The largest request the device admits for each limit.
    pub maxima: RequestedLimits,
    /// The newest events the device's event store keeps when a project sets none (0 in the
    /// record's section 7).
    pub event_store_default: u32,
    /// The most a project may set for the device's event store; a record above it is refused.
    pub event_store_max: u32,
    /// The bytes of the slot that holds the program and its record, on a device that has one.
    pub application_slot_bytes: Option<u64>,
    /// The bytes of memory the device has for a program, which the program's memory figure must fit
    /// (specification 44 §10.4). A chip measures it at boot, before it loads a program; a computer
    /// has no maximum.
    pub program_memory_bytes: Option<u64>,
    /// The keys whose signatures the device trusts (specification 44 §5.11): a device that names
    /// keys admits only an image one of them signed; one that names none checks no signature; one
    /// whose list holds an entry it cannot read admits none.
    pub trusted_keys: &'static [TrustedKey],
    /// What the device offers compiled programs, on a device whose versions name
    /// [`ProgramVersion::NATIVE_IMAGE`] (specification 44 §10.2).
    pub native: Option<NativeTarget>,
}

/// What a device offers compiled programs (specification 44 §10.2, steps 2 and 6, and NX-10): the
/// CPU it runs a module on, the bytes of the task stack a module's entry points run on, and the most
/// statements one task activation may execute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeTarget {
    /// The CPU.
    pub target: crate::native::image::Target,
    /// The bytes of the task stack that a program's stack bound must fit (specification 44 §8.5).
    pub task_stack_bytes: u64,
    /// The statement budget of one activation (specification 44 NX-10).
    pub max_statements: u32,
}

impl NativeTarget {
    /// The device the kernel admits an image against (specification 44 §10.2), with
    /// `program_memory_bytes`, the memory the device has for programs, and of `descriptor` the keys
    /// whose signatures it trusts (§5.11), its components and its wall clock; a device without a
    /// maximum, a computer, admits every memory figure.
    #[must_use]
    pub fn device(
        self,
        program_memory_bytes: Option<u64>,
        descriptor: &DeviceDescriptor,
    ) -> crate::native::program::Device {
        crate::native::program::Device {
            target: self.target,
            program_memory: program_memory_bytes.unwrap_or(u64::MAX),
            task_stack: self.task_stack_bytes,
            max_statements: self.max_statements,
            trusted_keys: descriptor.trusted_keys,
            components: descriptor.components,
            wall_clock: Capabilities::WALL_CLOCK
                .missing_from(descriptor.capabilities)
                .is_empty(),
        }
    }
}

/// What a device that runs compiled programs runs.
const NATIVE_VERSIONS: &[ProgramVersion] = &[ProgramVersion::NATIVE_IMAGE];

/// The bytes of the task stack a computer gives a module's entry points: within the 2 MiB of the
/// scan thread that runs them (specification 44 §8.5, NX-15).
pub const HOSTED_TASK_STACK_BYTES: u64 = 1 << 20;

/// The statements one task activation may execute on a computer, specification 44 NX-10's default.
pub const HOSTED_MAX_STATEMENTS: u32 = 1_000_000;

impl DeviceDescriptor {
    /// A computer, Linux, macOS or Windows, whose runtime has the `components` compiled into it. It has
    /// no maximum for any limit, keeps the newest 1,000 events by default and admits at most
    /// 1,000,000, and has no application slot (specification 34 HOST-02). On a CPU of specification 44 §4.4 it runs program images of that CPU, with a
    /// task stack of 1 MiB and a budget of 1,000,000 statements per activation (specification 44
    /// §8.8); on any other CPU it runs no program.
    #[must_use]
    pub fn hosted(components: &'static [Component]) -> Self {
        let unbounded = super::wide(usize::MAX);
        let native = crate::native::image::Target::this_cpu().map(|target| NativeTarget {
            target,
            task_stack_bytes: HOSTED_TASK_STACK_BYTES,
            max_statements: HOSTED_MAX_STATEMENTS,
        });
        Self {
            program_versions: if native.is_some() {
                NATIVE_VERSIONS
            } else {
                &[]
            },
            scheduling_profiles: &[SchedulingProfile::COOPERATIVE_RESOURCE_V1],
            numeric_contracts: &[NumericContract::V1],
            timing_evidence: TimingEvidence::UNQUALIFIED,
            capabilities: Capabilities::WALL_CLOCK,
            components,
            configured_by_record: false,
            maxima: RequestedLimits::from_values([unbounded; LimitKind::ALL.len()]),
            event_store_default: 1_000,
            event_store_max: 1_000_000,
            application_slot_bytes: None,
            program_memory_bytes: None,
            trusted_keys: &[],
            native,
        }
    }
}

/// Checks `needs`, those of a program's code or of a configuration, against the components of `device`
/// (specification 34 §5.1.1, admission step 5).
///
/// # Errors
///
/// `RuntimeError::DeploymentRefused` with the first component that the device does not implement, or
/// implements only in an earlier version.
pub fn admit_needs(
    needs: impl IntoIterator<Item = Need>,
    device: &DeviceDescriptor,
) -> Result<(), RuntimeError> {
    needs.into_iter().try_for_each(|need| {
        need.check(device.components)
            .map_err(|unmet| RuntimeError::DeploymentRefused(AdmissionRefusal::Component(unmet)))
    })
}

impl DeploymentRecord {
    /// Whether the record is the one of `program`: its length and its SHA-256 (admission step 1).
    #[must_use]
    pub fn is_of(&self, program: &[u8]) -> bool {
        usize::try_from(self.application.program_bytes).ok() == Some(program.len())
            && identity::sha256(program) == self.application.program_sha256
    }
}

/// Admit `program` with its `record` on `device`, before any state exists. The checks run in
/// the order of specification 34 §5.1.1, and the first that fails refuses the deployment.
/// Nothing is constructed either way.
///
/// # Errors
///
/// `RuntimeError::DeploymentRefused` with the reason and its numbers.
pub fn admit(
    record: &DeploymentRecord,
    program: &[u8],
    device: &DeviceDescriptor,
) -> Result<(), RuntimeError> {
    let refuse = |reason| Err(RuntimeError::DeploymentRefused(reason));
    if !record.is_of(program) {
        return refuse(AdmissionRefusal::ProgramMismatch);
    }
    let version = record.application.program_version;
    if !device.program_versions.contains(&version) {
        return refuse(AdmissionRefusal::ProgramVersion {
            major: version.major,
            minor: version.minor,
        });
    }
    let needs = &record.contracts;
    if !device
        .scheduling_profiles
        .contains(&needs.scheduling_profile)
    {
        return refuse(AdmissionRefusal::SchedulingProfile(
            needs.scheduling_profile,
        ));
    }
    if !device.numeric_contracts.contains(&needs.numeric_contract) {
        return refuse(AdmissionRefusal::NumericContract(needs.numeric_contract));
    }
    if needs.timing_evidence > device.timing_evidence {
        return refuse(AdmissionRefusal::TimingEvidence {
            required: needs.timing_evidence,
            available: device.timing_evidence,
        });
    }
    let missing = needs.capabilities.missing_from(device.capabilities);
    if !missing.is_empty() {
        return refuse(AdmissionRefusal::Capability(missing));
    }
    admit_needs(record.needs.iter().copied(), device)?;
    if device.configured_by_record {
        admit_needs(record.configuration.needs(), device)?;
    }
    // A compiled image imports nothing: the program library is compiled into it (specification
    // 34 §5.2.1, specification 44 §6.9). A record that lists an import is another program's.
    if !record.imports.is_empty() {
        return refuse(AdmissionRefusal::ProgramMismatch);
    }
    for (limit, requested) in record.limits.values() {
        // A request above this target's address range cannot be held, whatever its maximum.
        let maximum = device.maxima.get(limit).min(super::wide(usize::MAX));
        if requested > maximum {
            return refuse(AdmissionRefusal::Limit {
                limit,
                requested,
                maximum,
            });
        }
    }
    // Step 7 also bounds the record's section-7 event-store capacity: 0 keeps the device's
    // default, and a non-zero request may not be above the device's maximum (specification 34
    // §5.1.1, section 7).
    let requested_capacity = record.configuration.event_capacity;
    if requested_capacity != 0 && requested_capacity > device.event_store_max {
        return refuse(AdmissionRefusal::EventStore {
            requested: requested_capacity,
            maximum: device.event_store_max,
        });
    }
    if let Some(available) = device.application_slot_bytes {
        let needed = super::wide(program.len()).saturating_add(super::wide(record.encoded_len()));
        if needed > available {
            return refuse(AdmissionRefusal::ApplicationSlot { needed, available });
        }
    }
    Ok(())
}
