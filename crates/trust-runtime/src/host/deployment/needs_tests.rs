//! The tools' check of a program before its upload, as specification 34 §5.1.1 and specification 52 RC-43
//! have it, against a scripted device that reports the `capabilities` a test gives it. It refuses every
//! upload, so a program that passes the check ends with that refusal, and its requests are two. The
//! components are those of specification 34 Appendix H.3; the refusals are the device's own of §5.1.1.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;
use trust_runtime_client::ByteStream;
use trust_runtime_core::deployment::IoDriver;
use trust_runtime_core::native::image::{
    type_kind, AreaRecord, CodeImage, EntryKind, EntryRecord, FamilyRecord, FileRecord,
    ImageWriter, InstanceRecord, IoBindRecord, KindRecord, MemoryFigure, NeedRecord, Record,
    RetainRecord, SectionId, StmtRecord, StringPool, SymbolRecord, TaskRecord, TypeRecord, NONE,
    TABLE_PREFIX_BYTES,
};
use trust_runtime_services::installation::encode_image;
use trust_runtime_services::loading::project_clients::ProjectClients;

use super::super::{online_change, program};
use super::*;

/// The smallest image that reads with its tables: every required section, for `target` and the kernel
/// interface `interface`, of a program that reads the wall clock or not. One with `needs` has library code,
/// whose needs they are: the global `Socket`, a block of the family `Comm.sockets`.
pub(crate) fn small_image(
    target: Target,
    interface: u32,
    wall_clock: bool,
    needs: &[(&str, u32)],
) -> Vec<u8> {
    let mut strings = StringPool::new();
    let needs: Vec<_> = needs
        .iter()
        .map(|&(name, version)| NeedRecord {
            name: strings.add(name),
            version,
        })
        .collect();
    let mut writer = ImageWriter::new(target, u16::try_from(interface).expect("a version"));
    writer.wall_clock = wall_clock;
    writer.module(CodeImage {
        code: vec![0; 8],
        rodata: Vec::new(),
        rodata_distance: 8,
    });
    writer.section(SectionId::Init, Vec::new());
    writer.table::<TaskRecord>(&[], &[]);
    writer.table::<IoBindRecord>(&[], &[]);
    writer.table::<StmtRecord>(&[], &[]);
    writer.table::<RetainRecord>(&[], &[]);
    writer.table::<FileRecord>(&[], &[]);
    let figure = [0; MemoryFigure::BYTES];
    writer.section(SectionId::MemFig, figure.to_vec());
    if needs.is_empty() {
        writer.table::<EntryRecord>(&[], &[]);
        writer.table::<AreaRecord>(&[], &[]);
        writer.table::<SymbolRecord>(&[], &[]);
        writer.table::<TypeRecord>(&[], &[]);
    } else {
        writer.table(&needs, &[]);
        library_code(&mut writer, &mut strings);
    }
    writer.section(SectionId::Strings, strings.into_bytes());
    writer.finish().expect("an image")
}

/// Writes the tables of the global `Socket`, the one block of the family `Comm.sockets`, of 8 bytes at the
/// start of the global area, as specification 44 §8.11 has them.
fn library_code(writer: &mut ImageWriter, strings: &mut StringPool) {
    const BYTES: u32 = 8;
    let socket = strings.add("Socket");
    let entry = |kind: EntryKind| EntryRecord {
        kind: kind as u32,
        index: 0,
        code_offset: 0,
    };
    let entries = [
        EntryKind::LibraryExchange,
        EntryKind::LibraryOperation,
        EntryKind::LibraryLifecycle,
    ];
    writer.table(&entries.map(entry), &[]);
    let globals = AreaRecord {
        id: 4,
        length: BYTES.into(),
        alignment: 8,
        flags: 0,
        init_offset: 0,
    };
    writer.table(&[globals], &[]);
    let global = SymbolRecord {
        canonical: strings.add("SOCKET"),
        display: socket,
        type_index: 0,
        area: 4,
        flags: 0,
        noinit: false,
        hidden: false,
        owner: 0,
        offset: 0,
        size: BYTES,
        parent: NONE,
        pou: NONE,
    };
    writer.table(&[global], &[]);
    let block = TypeRecord {
        kind: type_kind::FUNCTION_BLOCK,
        name: strings.add("TcpClient"),
        size: BYTES,
        alignment: 8,
        detail: u32::try_from(TABLE_PREFIX_BYTES + TypeRecord::BYTES).expect("the table's length"),
        count: 0,
    };
    // It extends no block and has no interface.
    writer.table(&[block], &[NONE, 0].map(u32::to_le_bytes).concat());
    let family = FamilyRecord {
        library: strings.add("Comm"),
        name: strings.add("sockets"),
        version: 1,
        converts_from: NONE,
        alignment: 8,
        queue_bytes: 16,
        largest_record: 8,
        kinds: 1,
        instances: 1,
        ..FamilyRecord::default()
    };
    writer.table(&[family], &[]);
    writer.table(&[KindRecord::default()], &[]);
    let instance = InstanceRecord {
        path: socket,
        area: 4,
        ..InstanceRecord::default()
    };
    writer.table(&[instance], &[]);
}

/// A device behind a stream, with the types of the requests that it was sent.
#[derive(Debug)]
struct Device {
    /// The result of `capabilities`.
    capabilities: Value,
    asked: Arc<Mutex<Vec<String>>>,
    line: Vec<u8>,
    replies: VecDeque<u8>,
}

impl Read for Device {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.replies.read(buf)
    }
}

impl Write for Device {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        for &byte in buf {
            if byte != b'\n' {
                self.line.push(byte);
                continue;
            }
            let request: Value = serde_json::from_slice(&self.line).expect("a JSON request");
            self.line.clear();
            let kind = request["type"].as_str().expect("a request type");
            self.asked.lock().expect("the list").push(kind.into());
            let id = &request["id"];
            let reply = match kind {
                "capabilities" => json!({ "id": id, "ok": true, "result": self.capabilities }),
                _ => json!({ "id": id, "ok": false, "error": "transfer busy" }),
            };
            self.replies.extend(format!("{reply}\n").into_bytes());
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl ByteStream for Device {
    fn set_timeout(&self, _timeout: Duration) -> io::Result<()> {
        Ok(())
    }
}

/// How `step` ends with a device that reports `capabilities`, and the requests that it sent.
fn sent_to(
    capabilities: Value,
    step: impl FnOnce(&mut ControlClient) -> anyhow::Result<()>,
) -> (String, Vec<String>) {
    let asked = Arc::default();
    let device = Device {
        capabilities,
        asked: Arc::clone(&asked),
        line: Vec::new(),
        replies: VecDeque::new(),
    };
    let mut client = ControlClient::from_stream(device, None);
    let error = step(&mut client).expect_err("the device takes no upload");
    let asked = asked.lock().expect("the list").clone();
    (error.to_string(), asked)
}

/// How the install of `container` ends with a device that reports `capabilities`.
fn installed(capabilities: Value, container: &[u8]) -> (String, Vec<String>) {
    let wait = Duration::from_secs(1);
    sent_to(capabilities, |client| {
        let project = ProjectClients::default();
        program(client, container, &project, false, wait, wait).map(|_| ())
    })
}

/// How the online change to `image` ends with a device that reports `capabilities`.
fn changed(capabilities: Value, image: &[u8]) -> (String, Vec<String>) {
    let wait = Duration::from_secs(1);
    sent_to(capabilities, |client| {
        online_change(client, image, wait, wait).map(|_| ())
    })
}

/// A container of a program that reads the wall clock or not and needs `needs`, with its record as
/// `change` leaves it.
fn container(
    wall_clock: bool,
    needs: &[(&str, u32)],
    change: impl FnOnce(&mut DeploymentRecord),
) -> Vec<u8> {
    let image = small_image(Target::Rv32imac, INTERFACE_VERSION, wall_clock, needs);
    recorded(&image, change)
}

/// A container of the program `image`, with its record as `change` leaves it.
fn recorded(image: &[u8], change: impl FnOnce(&mut DeploymentRecord)) -> Vec<u8> {
    let mut record = DeploymentRecord::for_image(image, [0; 32]).expect("a record");
    change(&mut record);
    encode_image(1, image, &record.encode().expect("its bytes")).expect("a container")
}

/// The configuration's driver `name`.
fn driver(name: &str, enabled: bool) -> IoDriver {
    IoDriver {
        name: name.into(),
        enabled,
        inputs: Vec::new(),
        outputs: Vec::new(),
        params: None,
    }
}

/// The `capabilities` of a device with digital inputs and outputs in version 3, sockets in version 1, a
/// component that this release does not know, and no wall clock.
fn small_device() -> Value {
    json!({
        "capabilities": [],
        "components": [
            { "name": "gpio", "version": 3 },
            { "name": "net", "version": 1 },
            { "name": "telepathy", "version": 1 },
        ],
    })
}

/// What a program that passes the check ends with: the device's refusal of its upload, the second request.
fn begun() -> (String, Vec<String>) {
    (
        "transfer.begin failed: transfer busy".into(),
        vec!["capabilities".into(), "transfer.begin".into()],
    )
}

/// The refusal `text` before any byte of the program is sent.
fn refused(text: &str) -> (String, Vec<String>) {
    (text.into(), vec!["capabilities".into()])
}

/// §5.1.1: what the program's code needs, what the configuration in its record needs and the wall clock are
/// checked against the device's `capabilities` before `transfer.begin`; a later version of a component
/// serves the program, and a disabled driver needs nothing. Catches a program that is sent, and erases the
/// installed one's slot, only to be refused; a check that forgets the code, the configuration or the
/// clock; and one that refuses a device for a version or a component that this release does not know.
#[test]
fn a_program_that_needs_what_the_device_lacks_is_refused_before_its_upload() {
    let runs = container(false, &[("net", 1)], |record| {
        record.configuration.io_drivers = vec![driver("gpio", true), driver("pwm", false)];
    });
    assert_eq!(installed(small_device(), &runs), begun());

    let pwm = container(false, &[], |record| {
        record.configuration.io_drivers = vec![driver("gpio", true), driver("pwm", true)];
    });
    let lacks_pwm = refused("the program needs pwm, which the device does not implement");
    assert_eq!(installed(small_device(), &pwm), lacks_pwm);

    let debugging = container(false, &[], |record| {
        record.configuration.control_debug_enabled = true;
    });
    let lacks_debug = refused("the program needs debug, which the device does not implement");
    assert_eq!(installed(small_device(), &debugging), lacks_debug);

    let later = container(false, &[("net", 2)], |_| {});
    let earlier_net =
        refused("the program needs net version 2, the device implements net version 1");
    assert_eq!(installed(small_device(), &later), earlier_net);

    let clock = container(true, &[], |_| {});
    let lacks_clock = refused("the device lacks the platform wall clock");
    assert_eq!(installed(small_device(), &clock), lacks_clock);
    let mut with_clock = small_device();
    with_clock["capabilities"] = json!(["wall_clock"]);
    assert_eq!(installed(with_clock.clone(), &clock), begun());

    // A capability of a later release, bit 5, beside the clock.
    let sixth = container(true, &[], |record| {
        record.contracts.capabilities = Capabilities(0b10_0001);
    });
    let lacks_sixth = refused("the device lacks capability bit 5");
    assert_eq!(installed(with_clock.clone(), &sixth), lacks_sixth);
    with_clock["capabilities"] = json!(["wall_clock", "capability_bit_5"]);
    assert_eq!(installed(with_clock, &sixth), begun());
}

/// §11.2 (G756): a computer keeps its own `runtime.toml` and `io.toml` beside a record that names no
/// resource, as a project without a `runtime.toml` gives it, so such a record's drivers need nothing there;
/// a record with a resource needs them, and a chip takes both records' configurations. Catches a program
/// refused for a driver that the computer never starts, and one that a chip is sent although it lacks the
/// driver's hardware.
#[test]
fn a_computer_keeps_its_configuration_beside_a_record_without_a_resource() {
    let lacks_pwm = refused("the program needs pwm, which the device does not implement");
    for (target, resource, expected) in [
        (Target::Aarch64, "", begun()),
        (Target::Aarch64, "Station", lacks_pwm.clone()),
        (Target::Rv32imac, "", lacks_pwm.clone()),
        (Target::Rv32imac, "Station", lacks_pwm),
    ] {
        let image = small_image(target, INTERFACE_VERSION, false, &[]);
        let program = recorded(&image, |record| {
            record.configuration.resource_name = resource.into();
            record.configuration.io_drivers = vec![driver("pwm", true)];
        });
        assert_eq!(
            installed(small_device(), &program),
            expected,
            "{target:?} {resource:?}"
        );
    }
}

/// §5.1.1 and specification 44 §10.2, step 5: a record that says something else than its image about what
/// the code needs is refused without a request. Catches an install that hides a need of the code from the
/// check by its record.
#[test]
fn a_record_that_disagrees_with_its_image_is_refused_without_a_request() {
    let hides = container(false, &[("net", 1)], |record| record.needs.clear());
    let other_needs = "the deployment record lists other needs than the program image";
    assert_eq!(
        installed(small_device(), &hides),
        (other_needs.into(), Vec::new())
    );
}

/// §5.1.1: a device whose `capabilities` lists no components is of an earlier release, which runs no
/// program of this one. Catches a program that is sent to it, and one that is said to need a component
/// although the device could hold it.
#[test]
fn a_device_of_an_earlier_release_is_refused_as_one() {
    let earlier = json!({ "capabilities": ["wall_clock"] });
    let needs_nothing = container(false, &[], |_| {});
    let (error, asked) = installed(earlier, &needs_nothing);
    assert!(
        error.starts_with("the runtime is of an earlier truST release"),
        "{error}"
    );
    assert_eq!(asked, ["capabilities"]);
}

/// §5.1.1 and §11.3: an online change brings no configuration, so its image alone is checked, its needs and
/// the wall clock. Catches a change that is sent although the device lacks what its code needs.
#[test]
fn an_online_change_is_checked_by_its_image() {
    let image = |wall_clock, needs: &[(&str, u32)]| {
        small_image(Target::Rv32imac, INTERFACE_VERSION, wall_clock, needs)
    };
    assert_eq!(
        changed(small_device(), &image(false, &[("net", 1)])),
        begun()
    );
    let lacks_can = refused("the program needs can, which the device does not implement");
    assert_eq!(
        changed(small_device(), &image(false, &[("can", 1), ("net", 1)])),
        lacks_can
    );
    let lacks_clock = refused("the device lacks the platform wall clock");
    assert_eq!(changed(small_device(), &image(true, &[])), lacks_clock);
}

/// Specification 44 §10.2, steps 1 to 5: a file that does not read, a program that another release built,
/// one with the record of another and one whose tables do not read go to the device, whose own checks name
/// the reason. Catches a tool that refuses the program of a device's own release because its own is
/// another, and one that names a component where the device names what is wrong with the program.
#[test]
fn what_this_release_did_not_build_goes_to_the_device() {
    let sent = (
        String::from("transfer.begin failed: transfer busy"),
        vec![String::from("transfer.begin")],
    );
    assert_eq!(installed(small_device(), &[7; 100]), sent);

    let other = small_image(Target::Rv32imac, INTERFACE_VERSION + 1, true, &[]);
    let record = DeploymentRecord::for_image(&other, [0; 32]).expect("a record");
    let record = record.encode().expect("its bytes");
    let container = encode_image(1, &other, &record).expect("a container");
    assert_eq!(installed(small_device(), &container), sent);
    assert_eq!(changed(small_device(), &other), sent);

    let ours = small_image(Target::Rv32imac, INTERFACE_VERSION, true, &[]);
    let unreadable = encode_image(1, &ours, &record[..20]).expect("a container");
    assert_eq!(installed(small_device(), &unreadable), sent);

    // The record of the other program, and an image whose needs do not read: each of its own reason.
    let of_the_other = encode_image(1, &ours, &record).expect("a container");
    assert_eq!(installed(small_device(), &of_the_other), sent);
    let repeated = [("can", 1), ("can", 1)];
    let repeated = small_image(Target::Rv32imac, INTERFACE_VERSION, false, &repeated);
    assert_eq!(changed(small_device(), &repeated), sent);
}
