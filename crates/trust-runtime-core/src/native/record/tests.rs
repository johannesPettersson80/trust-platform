//! The deployment record of an image (specification 44 §10.1): every field from the image's own
//! tables, so that admission and the loader see what the image holds.

use alloc::string::ToString;

use crate::components::{Component, Need};
use crate::deployment::ProgramVersion;
use crate::deployment::{
    sha256, AdmissionRefusal, Capabilities, DeploymentRecord, NumericContract, ProcessImageSummary,
    SchedulingProfile, TaskSummary, TimingEvidence,
};
use crate::error::RuntimeError;
use crate::native::admission::{admit, admit_recorded, Device, Refusal};
use crate::native::image::{sample_with_library, Image, NeedRecord, Target};
use crate::native::program::tests::{image, output_bit, writer_with};

/// The test image: `MAIN` in the task `Fast` of 10 ms and priority 1, no `SINGLE`, its output bit
/// bound to `%QX0.1` in a one-byte output area, no input or marker byte, nothing retained.
fn test_image() -> alloc::vec::Vec<u8> {
    image(0, 100, 64, Target::X86_64)
}

/// The record names the image by its SHA-256, its length and the compiled-image version, and
/// carries the configuration identity it was given. A record that named STBC 3.0, or the hash of
/// another file, would let a device admit the wrong program.
#[test]
fn the_record_names_the_image() {
    let bytes = test_image();
    let configuration = [7u8; 32];
    let record = DeploymentRecord::for_image(&bytes, configuration).expect("the image describes");
    assert_eq!(record.application.program_sha256, sha256(&bytes));
    assert_eq!(record.application.program_bytes as usize, bytes.len());
    assert_eq!(
        record.application.program_version,
        ProgramVersion::NATIVE_IMAGE
    );
    assert_eq!(
        record.application.program_version,
        ProgramVersion::new(44, 1)
    );
    assert_eq!(record.application.program_flags, 0);
    assert_eq!(record.application.configuration_sha256, configuration);
    // Nothing is retained: the identity is SHA-256 of no bytes (FIPS 180-4).
    assert_eq!(
        record.application.retain_schema_sha256[..4],
        [0xe3, 0xb0, 0xc4, 0x42]
    );
}

/// The process image and the tasks are the image's: one output byte, one binding, the task of 10 ms
/// at priority 1 started by its interval; the record requests that one byte of process image and
/// no preparation limit (specification 44 §10.2, steps 1 and 5). A record with the hosted defaults
/// would make a chip claim the wrong lines or schedule the wrong tasks, and one that requested no
/// process image would pass a device's maximum whatever the program binds.
#[test]
fn the_record_carries_the_process_image_and_the_tasks() {
    let record = DeploymentRecord::for_image(&test_image(), [0; 32]).expect("the image describes");
    assert_eq!(
        record.process_image,
        ProcessImageSummary {
            input_bytes: 0,
            output_bytes: 1,
            marker_bytes: 0,
            bindings: 1,
        }
    );
    assert_eq!(
        record.tasks,
        [TaskSummary {
            interval_nanos: 10_000_000,
            priority: 1,
            event: false,
        }]
    );
    assert_eq!(
        record.contracts.scheduling_profile,
        SchedulingProfile::COOPERATIVE_RESOURCE_V1
    );
    assert_eq!(record.contracts.numeric_contract, NumericContract::V1);
    assert_eq!(
        record.contracts.timing_evidence,
        TimingEvidence::UNQUALIFIED
    );
    assert_eq!(record.contracts.capabilities, Capabilities::NONE);
    assert!(record.imports.is_empty());
    // An image is not prepared: it requests no preparation limit, only its process image.
    for (limit, value) in record.limits.values() {
        let expected = u64::from(limit == crate::deployment::LimitKind::ProcessImageBytes);
        assert_eq!(value, expected, "{limit:?}");
    }
    // The record encodes and decodes as every record does.
    let encoded = record.encode().expect("the record encodes");
    assert_eq!(DeploymentRecord::decode(&encoded), Ok(record));
}

/// A damaged image has no record: a byte of the header changed fails the header's CRC.
#[test]
fn a_damaged_image_has_no_record() {
    let mut bytes = test_image();
    bytes[20] ^= 0xFF;
    assert!(matches!(
        DeploymentRecord::for_image(&bytes, [0; 32]),
        Err(RuntimeError::InvalidBundle(_))
    ));
}

/// Specification 44 §5.15 and 34 §5.1.1, section 11: the record of an image lists the system families
/// that the image needs, in the image's order, and none for an image without library code. Catches a
/// record that would let a device without sockets take a program that opens one.
#[test]
fn the_record_lists_what_the_image_needs() {
    let bytes = sample_with_library(
        |library| {
            let names = ["can", "net"].map(|name| library.strings.add(name));
            let need = |name, version| NeedRecord { name, version };
            library.needs = Some([need(names[0], 1), need(names[1], 2)].into());
        },
        None,
    );
    let record = DeploymentRecord::for_image(&bytes, [0; 32]).expect("the image describes");
    let need = |component, version| Need { component, version };
    assert_eq!(
        record.needs,
        [need(Component::Can, 1), need(Component::Net, 2)]
    );
    let image = Image::parse(&bytes).expect("the image reads");
    assert_eq!(record.agrees_with(&image), Ok(()));

    // Another version, a need too few and one too many are three other lists.
    for needs in [
        [need(Component::Can, 1), need(Component::Net, 1)].to_vec(),
        [need(Component::Net, 2)].to_vec(),
        [
            need(Component::Can, 1),
            need(Component::Net, 2),
            need(Component::Serial, 1),
        ]
        .to_vec(),
    ] {
        let mut other = record.clone();
        other.needs = needs;
        assert_eq!(
            other.agrees_with(&image).expect_err("refused").to_string(),
            "the deployment record lists other needs than the program image"
        );
    }
    let without = DeploymentRecord::for_image(&test_image(), [0; 32]).expect("the image describes");
    assert!(without.needs.is_empty());
}

/// Specification 44 §10.2, step 5: the header's flag of a program that reads the wall clock and the
/// record's capability say the same, and a device without a wall clock refuses the image also where it
/// comes without a record, as an online change does. Catches a changed record that hides the need from
/// the first check, and a program that would read the clock of a device that has none.
#[test]
fn a_program_that_reads_the_wall_clock_says_so_twice() {
    let mut writer = writer_with(0, 100, 64, Target::X86_64, output_bit(), 0, 0);
    writer.wall_clock = true;
    let bytes = writer.finish().expect("the image");
    let reads = Image::parse(&bytes).expect("the image reads");
    let record = DeploymentRecord::for_image(&bytes, [0; 32]).expect("the image describes");
    assert_eq!(record.contracts.capabilities, Capabilities::WALL_CLOCK);
    assert_eq!(record.agrees_with(&reads), Ok(()));

    let disagree = "the deployment record and the program image disagree about the wall clock";
    let mut hidden = record.clone();
    hidden.contracts.capabilities = Capabilities::NONE;
    let other = test_image();
    let reads_none = Image::parse(&other).expect("the image reads");
    for refused in [hidden.agrees_with(&reads), record.agrees_with(&reads_none)] {
        assert_eq!(refused.expect_err("refused").to_string(), disagree);
    }

    let device = |wall_clock| Device {
        wall_clock,
        ..device()
    };
    let refusal = admit(&bytes, &device(false)).err().expect("refused");
    assert_eq!(refusal, Refusal::WallClock);
    assert_eq!(
        refusal.to_string(),
        "the program reads the wall clock, which this runtime does not have"
    );
    assert!(admit(&bytes, &device(true)).is_ok());
    assert!(admit(&other, &device(false)).is_ok());
}

/// A device for the test images, with every component, a wall clock and 1,000 bytes for programs.
fn device() -> Device {
    Device {
        target: Target::X86_64,
        program_memory: 1_000,
        task_stack: 4_096,
        max_statements: 1_000,
        trusted_keys: &[],
        components: &Component::ALL,
        wall_clock: true,
    }
}

/// Specification 44 §10.2: the record that comes with an image is compared with it at step 5, so an image
/// that step 2 refuses, of another kernel interface, gets that reason, and one that needs more memory
/// than the device has, step 6, gets the record's. Catches a record compared before the image's header
/// is known to be this kernel's, or only once the image was admitted, and one that is not compared.
#[test]
fn a_record_is_compared_with_its_image_at_step_five() {
    let bytes = test_image();
    let record = DeploymentRecord::for_image(&bytes, [0; 32]).expect("the image describes");
    assert!(admit_recorded(&bytes, &device(), &record).is_ok());

    let mut other = record.clone();
    other.needs = [Need {
        component: Component::Net,
        version: 1,
    }]
    .into();
    let disagrees = Some(Refusal::Record(AdmissionRefusal::OtherNeeds));
    assert_eq!(admit_recorded(&bytes, &device(), &other).err(), disagrees);
    let small = Device {
        program_memory: 1,
        ..device()
    };
    assert_eq!(admit_recorded(&bytes, &small, &other).err(), disagrees);
    assert!(matches!(
        admit_recorded(&bytes, &small, &record).err(),
        Some(Refusal::Memory { .. })
    ));
    let elsewhere = Device {
        target: Target::Rv32imac,
        ..device()
    };
    assert!(matches!(
        admit_recorded(&bytes, &elsewhere, &other).err(),
        Some(Refusal::Target { .. })
    ));
    assert_eq!(
        RuntimeError::from(Refusal::Record(AdmissionRefusal::OtherNeeds)),
        RuntimeError::DeploymentRefused(AdmissionRefusal::OtherNeeds)
    );
}
