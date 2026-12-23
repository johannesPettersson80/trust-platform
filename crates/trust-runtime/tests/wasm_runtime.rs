//! The WebAssembly runtime under a host (specification 44 NX-17 to NX-19): the release module of
//! `trust-platform-wasm`, run by the test's host on the Wasmi engine, has exactly the host
//! interface, boots, takes ST programs over its control link as a chip does, runs their scans on the
//! host's process image on the host's clock, changes its program online and keeps its retained
//! values across a boot.
//!
//! The host advances its clock to each deadline the instance waits for, as a co-simulation does
//! (NX-19, `monotonic_ns`), so every count below is exact. The JavaScript host that truST ships runs
//! the same module under Node.js (NX-21, `wasm_runtime/node.rs`).

#[path = "wasm_runtime/host.rs"]
mod host;
#[path = "wasm_runtime/link.rs"]
mod link;
#[path = "wasm_runtime/node.rs"]
mod node;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};

use base64::Engine as _;
use serde_json::{json, Value};
use smol_str::SmolStr;
use trust_runtime::bundle_template::{build_io_config_auto, render_io_toml, render_runtime_toml};
use trust_runtime::native::rust_pous::{write_declarations, Written};
use trust_runtime_client::ControlClient;
use wasmi::{Engine, ExternType, Module, ValType};

use host::{erased_storage, Host};
use link::HostLink;

/// The bytes of each program slot and each checkpoint slot the tests give the instance: whole
/// units of 4,096 bytes (NX-19).
const PROGRAM_SLOT: usize = 1 << 20;
const CHECKPOINT_SLOT: usize = 64 << 10;

/// The storage of a new device: every area erased.
fn new_storage() -> Vec<Vec<u8>> {
    erased_storage(PROGRAM_SLOT, CHECKPOINT_SLOT)
}

/// One second of the instance's monotonic clock.
const SECOND_NS: u64 = 1_000_000_000;

/// The program the tests install: it reads `level` from the input image and writes the output
/// image (bytes at the addresses' byte offsets, little-endian; specification 11, "Process-image
/// interface"): `lamp` bit 0 of byte 0, `doubled` bytes 2 and 3, `scans` bytes 4 to 7 and the
/// retained `total` bytes 8 to 11.
const PROGRAM: &str = "\
PROGRAM Main
VAR
    level AT %IW0 : INT;
    lamp AT %QX0.0 : BOOL;
    doubled AT %QW2 : INT;
    scans AT %QD4 : UDINT;
    total_out AT %QD8 : UDINT;
END_VAR
VAR RETAIN
    total : UDINT;
END_VAR
lamp := TRUE;
doubled := level * 2;
scans := scans + 1;
total := total + 1;
total_out := total;
END_PROGRAM

CONFIGURATION Plant
RESOURCE Controller ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";

/// A crate of Rust POUs (specification 48 §6): a function block that counts its calls in its
/// instance, a function that triples its input, and one that reads two constant tables.
const RUST_POUS: &str = r#"#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

/// Counts its calls.
#[trust_fb(name = "CALL_COUNTER")]
#[budget("1us")]
pub struct CallCounter {
    #[output] pub count: i32,
}

impl Body for CallCounter {
    fn body(&mut self, cx: &mut Cx) -> Result<(), Fault> {
        self.count = checked::add(cx, self.count, 1)?;
        Ok(())
    }
}

/// Three times its input, wrapping as a DINT's arithmetic does.
#[trust_function(name = "TRIPLED")]
#[budget("1us")]
pub fn tripled(_cx: &mut Cx, a: i32) -> Result<i32, Fault> {
    Ok(a.wrapping_mul(3))
}

const SPEEDS: [i32; 5] = [700, 1900, 400, 8800, 2300];
const LETTERS: [u8; 7] = *b"trustPL";

/// The sum of an entry of each of two constant tables.
#[trust_function(name = "TABLED")]
#[budget("1us")]
pub fn tabled(_cx: &mut Cx, n: u32) -> Result<i32, Fault> {
    let speed = SPEEDS.get((n % 5) as usize).copied().unwrap_or(0);
    let letter = LETTERS.get((n % 7) as usize).copied().unwrap_or(0);
    Ok(speed.wrapping_add(i32::from(letter)))
}
"#;

/// A program that calls the Rust POUs of [`RUST_POUS`] at each scan and writes what they give to
/// the output image: `scans` bytes 0 to 3, the counter's count bytes 4 to 7, `TRIPLED` of the
/// count, `times_three`, bytes 8 to 11, and `TABLED` of `scans`, `entries`, bytes 12 to 15. A
/// variable never takes a POU's name: Structured Text's names ignore case, and `tripled` would hide
/// the function `TRIPLED`.
const RUST_PROGRAM: &str = "\
PROGRAM Main
VAR
    counter : CALL_COUNTER;
    scans AT %QD0 : DINT;
    calls AT %QD4 : DINT;
    times_three AT %QD8 : DINT;
    entries AT %QD12 : DINT;
END_VAR
scans := scans + 1;
counter();
calls := counter.count;
times_three := TRIPLED(a := calls);
entries := TABLED(n := DINT_TO_UDINT(scans));
END_PROGRAM

CONFIGURATION Plant
RESOURCE Controller ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";

/// The release module of the WebAssembly runtime, built once per test program for
/// `wasm32-unknown-unknown` in a target folder of its own, as CI's and a host's build makes it.
fn runtime_module_path() -> &'static Path {
    static MODULE: OnceLock<PathBuf> = OnceLock::new();
    MODULE.get_or_init(|| {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("wasm-runtime");
        // The cargo that runs the tests, as the run's environment names it.
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| env!("CARGO").into());
        let output = Command::new(cargo)
            .current_dir(&workspace)
            .args([
                "build",
                "--locked",
                "-p",
                "trust-platform-wasm",
                "--target",
                "wasm32-unknown-unknown",
                "--profile",
                "wasm-release",
                "--target-dir",
            ])
            .arg(&target)
            .output()
            .expect("run cargo");
        assert!(
            output.status.success(),
            "the runtime's module did not build:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        target.join("wasm32-unknown-unknown/wasm-release/trust_platform_wasm.wasm")
    })
}

fn runtime_module() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| std::fs::read(runtime_module_path()).expect("the runtime's module"))
}

fn compiled() -> Module {
    Module::new(&Engine::default(), runtime_module()).expect("the module compiles")
}

/// A project of the test's own, removed when dropped.
struct Project {
    folder: PathBuf,
}

impl Project {
    /// A project of `program` whose I/O is the driver `driver`.
    fn new(name: &str, program: &str, driver: &str) -> Self {
        let folder = trust_test_support::unique_temp_path(&format!(
            "trust-wasm-runtime-{name}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(folder.join("src")).expect("the project folder");
        std::fs::write(
            folder.join("runtime.toml"),
            render_runtime_toml(&SmolStr::new("Controller"), 10),
        )
        .expect("runtime.toml");
        let io = build_io_config_auto(driver).expect("the I/O template");
        std::fs::write(folder.join("io.toml"), render_io_toml(&io)).expect("io.toml");
        std::fs::write(folder.join("src/main.st"), program).expect("the program");
        Self { folder }
    }

    /// Runs the program under the debugger's control, `runtime.control.mode = "debug"`, so that a
    /// `pause` holds its scan at a statement (specification 11 §6.13; specification 44 §13.2).
    fn debug_control(self) -> Self {
        let path = self.folder.join("runtime.toml");
        let text = std::fs::read_to_string(&path).expect("runtime.toml");
        let debug = text.replace(
            "mode = \"production\"\ndebug_enabled = false",
            "mode = \"debug\"\ndebug_enabled = true",
        );
        assert_ne!(debug, text, "the settings name the control mode");
        std::fs::write(&path, debug).expect("runtime.toml");
        self
    }

    /// Adds the crate `lib` of Rust POUs in the project's `rust` folder, with the declarations that
    /// `trust-dev rust declarations` writes (specification 48 §4, RU-24).
    fn with_crate(self, lib: &str) -> Self {
        let manifest = format!(
            "[package]\nname = \"wasm-pous\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
             [dependencies]\ntrust-plc = \"={}\"\n",
            env!("CARGO_PKG_VERSION")
        );
        for (path, text) in [
            ("rust/Cargo.toml", manifest.as_str()),
            ("rust/src/lib.rs", lib),
        ] {
            let file = self.folder.join(path);
            std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
            std::fs::write(file, text).expect("the file");
        }
        let written = write_declarations(&self.folder);
        assert!(matches!(written, Ok(Written::Wrote(_))), "{written:?}");
        self
    }

    /// Builds the project for WebAssembly with `trust-runtime build --target wasm32v1-none`
    /// (specification 44 §4.4) and returns the image and the container `ctl install` installs.
    fn build(&self) -> (Vec<u8>, Vec<u8>) {
        let output = Command::new(
            std::env::var_os("CARGO_BIN_EXE_trust-runtime")
                .expect("Cargo provides the trust-runtime binary to integration tests"),
        )
        .args(["build", "--project"])
        .arg(&self.folder)
        .args(["--target", "wasm32v1-none", "--ci"])
        .output()
        .expect("run trust-runtime build");
        assert!(
            output.status.success(),
            "the build failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let build = self.folder.join("build");
        (
            std::fs::read(build.join("program.wasm32v1-none.tpi")).expect("the image"),
            std::fs::read(build.join("install.wasm32v1-none.bin")).expect("the container"),
        )
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// A booted instance with a control client on its link.
struct Device {
    host: Arc<Mutex<Host>>,
    client: ControlClient,
}

impl Device {
    fn boot(module: &Module, areas: Vec<Vec<u8>>, cause: u32, boot: u32) -> Self {
        Self::attach(Host::boot(module, areas, cause, boot))
    }

    fn attach(host: Host) -> Self {
        let host = Arc::new(Mutex::new(host));
        let client = ControlClient::from_stream(HostLink::new(Arc::clone(&host)), None);
        Self { host, client }
    }

    /// The host alone, once the client's link to it is closed.
    fn into_host(self) -> Host {
        let Self { host, client } = self;
        drop(client);
        Arc::into_inner(host)
            .expect("the client held the only other reference")
            .into_inner()
            .expect("the host")
    }

    fn host(&self) -> std::sync::MutexGuard<'_, Host> {
        self.host.lock().expect("the host")
    }

    fn request(&mut self, kind: &str, params: Option<Value>) -> Value {
        self.client
            .request(kind, params)
            .unwrap_or_else(|error| panic!("{kind}: {error}; log {:?}", self.host().state().log))
    }

    fn state(&mut self) -> String {
        self.request("status", None)["state"]
            .as_str()
            .expect("status names a state")
            .to_string()
    }

    fn upload(&mut self, bytes: &[u8]) -> Value {
        upload(|kind, params| self.request(kind, params), bytes)
    }

    /// Installs `container`, which leaves the resource stopped, and starts it cold.
    fn install_and_start(&mut self, container: &[u8]) {
        let transfer = self.upload(container);
        self.request("program.install", Some(json!({"transfer": transfer})));
        assert_eq!(
            self.state(),
            "stopped",
            "an install leaves the resource stopped"
        );
        self.request("restart", Some(json!({"mode": "cold"})));
        let status = self.request("status", None);
        assert_eq!(
            status["state"],
            "running",
            "{status}; log {:?}",
            self.host().state().log
        );
    }

    /// The last output image the instance gave the host.
    fn outputs(&self) -> Vec<u8> {
        self.host()
            .state()
            .outputs
            .clone()
            .expect("the instance wrote its outputs")
            .0
    }
}

/// Uploads `bytes` through `request` in the parts `transfer.begin` asks for and returns the
/// transfer (specification 34 §11.2).
fn upload(mut request: impl FnMut(&str, Option<Value>) -> Value, bytes: &[u8]) -> Value {
    let digest: String = trust_runtime_core::deployment::sha256(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let begun = request(
        "transfer.begin",
        Some(json!({"bytes": bytes.len(), "sha256": digest})),
    );
    let transfer = begun["transfer"].clone();
    let part =
        usize::try_from(begun["part_bytes"].as_u64().expect("part_bytes")).expect("a part's bytes");
    for (index, chunk) in bytes.chunks(part).enumerate() {
        request(
            "transfer.part",
            Some(json!({
                "transfer": transfer,
                "offset": index * part,
                "data": base64::engine::general_purpose::STANDARD.encode(chunk),
                "crc32": format!("{:08x}", trust_runtime_core::crc32::checksum(chunk)),
            })),
        );
    }
    transfer
}

fn word(image: &[u8], offset: usize) -> i16 {
    i16::from_le_bytes([image[offset], image[offset + 1]])
}

fn double(image: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(image[offset..offset + 4].try_into().expect("four bytes"))
}

/// Specification 44 NX-19: the instance imports exactly the 17 functions of the module `trust`
/// with the interface's types, and exports exactly its five functions, its memory and its function
/// table. Catches an import the interface does not name, which a host would have to guess, and a
/// changed signature that breaks every host built against version 1.
#[test]
fn the_module_has_exactly_the_host_interface() {
    use ValType::{I32, I64};
    let module = compiled();
    let expected_imports: [(&str, &[ValType], &[ValType]); 17] = [
        ("monotonic_ns", &[], &[I64]),
        ("utc_ms", &[], &[I64]),
        ("wake_count", &[], &[I32]),
        ("wait_until_ns", &[I64, I32], &[I32]),
        ("watchdog", &[I32], &[I32]),
        ("feed", &[], &[]),
        ("inputs", &[I32, I32], &[I32]),
        ("outputs", &[I32, I32, I32], &[I32]),
        ("receive", &[I32, I32, I32], &[I32]),
        ("send", &[I32, I32], &[I32]),
        ("read", &[I32, I32, I32, I32], &[I32]),
        ("write", &[I32, I32, I32, I32], &[I32]),
        ("random", &[I32, I32], &[]),
        ("bind", &[I32, I32, I32, I32, I32, I32, I32], &[I32]),
        ("unbind", &[I32], &[]),
        ("reset", &[], &[]),
        ("diagnostic", &[I32, I32], &[]),
    ];
    let mut imports: Vec<(String, Vec<ValType>, Vec<ValType>)> = module
        .imports()
        .map(|import| {
            assert_eq!(
                import.module(),
                "trust",
                "{} is outside the interface",
                import.name()
            );
            let ExternType::Func(function) = import.ty() else {
                panic!("the import {} is no function", import.name());
            };
            (
                import.name().to_string(),
                function.params().to_vec(),
                function.results().to_vec(),
            )
        })
        .collect();
    imports.sort_by(|left, right| left.0.cmp(&right.0));
    let mut expected: Vec<(String, Vec<ValType>, Vec<ValType>)> = expected_imports
        .iter()
        .map(|(name, params, results)| ((*name).to_string(), params.to_vec(), results.to_vec()))
        .collect();
    expected.sort_by(|left, right| left.0.cmp(&right.0));
    assert_eq!(imports, expected);

    let mut exports: Vec<(String, String)> = module
        .exports()
        .map(|export| {
            let kind = match export.ty() {
                ExternType::Func(function) => {
                    format!("{:?} -> {:?}", function.params(), function.results())
                }
                ExternType::Memory(_) => String::from("memory"),
                ExternType::Table(_) => String::from("table"),
                ExternType::Global(_) => String::from("global"),
            };
            (export.name().to_string(), kind)
        })
        .collect();
    exports.sort();
    let function = |params: &[ValType], results: &[ValType]| format!("{params:?} -> {results:?}");
    let mut expected_exports = vec![
        (
            String::from("__indirect_function_table"),
            String::from("table"),
        ),
        (String::from("memory"), String::from("memory")),
        (
            String::from("trust_boot"),
            function(&[I64, I32, I32, I32, I32], &[I32]),
        ),
        (
            String::from("trust_interface_version"),
            function(&[], &[I32]),
        ),
        (String::from("trust_poll"), function(&[], &[I32])),
        (String::from("trust_resource_state"), function(&[], &[I32])),
        (String::from("trust_simulation"), function(&[I32], &[I32])),
    ];
    expected_exports.sort();
    assert_eq!(exports, expected_exports);
}

/// Specification 44 NX-19: a new instance on erased storage reports version 1, boots once, is
/// stopped without a program, answers `status` on its link as the platform `wasm` with the boot's
/// cause, refuses a second boot with its reason, and asks its host to reset after `device.reset`.
/// Catches a boot that runs twice over one instance's state and a reset the host never hears of.
#[test]
fn a_new_instance_boots_stopped_and_answers_on_its_link() {
    let module = compiled();
    let mut device = Device::boot(&module, new_storage(), 0, 1);
    assert_eq!(device.host().call::<i32>("trust_interface_version"), 1);
    // 1 is stopped (NX-19, `trust_resource_state`).
    assert_eq!(device.host().call::<i32>("trust_resource_state"), 1);
    let status = device.request("status", None);
    assert_eq!(status["state"], "stopped");
    assert_eq!(status["platform"], "wasm");
    // The cause of the boot and the host's boot count (specification 11, the runtime device
    // capabilities contract).
    let capabilities = device.request("capabilities", None);
    assert_eq!(
        capabilities["last_reset"]["cause"], "power_on",
        "{capabilities}"
    );
    assert_eq!(
        capabilities["last_reset"]["boot_count"], 1,
        "{capabilities}"
    );
    // The components of the browser's runtime (specification 34 Appendix H.3).
    let components: Vec<_> = capabilities["components"]
        .as_array()
        .expect("the components")
        .iter()
        .map(|component| component["name"].as_str().expect("a name"))
        .collect();
    assert_eq!(
        components,
        [
            "control",
            "debug",
            "deploy",
            "engine",
            "live-values",
            "traces"
        ]
    );

    let again = {
        let mut host = device.host();
        let log_before = host.state().log.len();
        let slot = |bytes: usize| u32::try_from(bytes).expect("a slot's bytes");
        let result = host.call_boot((0x1234, 1, 0, slot(PROGRAM_SLOT), slot(CHECKPOINT_SLOT)));
        assert!(
            host.state().log.len() > log_before,
            "a refused boot says why"
        );
        result
    };
    assert!(again < 0, "a second boot is refused: {again}");

    // The instance resets once the reply is sent and the client had the time to read it
    // (specification 34 TARGET-02 and TARGET-04).
    assert!(!device.host().state().reset);
    let reply = device.request("device.reset", None);
    assert_eq!(reply["status"], "resetting", "{reply}");
    device.host().run_for(SECOND_NS);
    assert!(
        device.host().state().reset,
        "device.reset asks the host to reset"
    );
}

/// Specification 44 NX-17 and NX-19, specification 34 §9 and §11.2: a program installed over the
/// link and started reads the host's input image and writes its output image every scan, on the
/// 10 ms beat of its task on the host's clock: exactly 100 scans in a second. A stop writes the
/// safe state (`%QX0.0` FALSE, the project's `[[io.safe_state]]`), and the next boot on the same
/// storage starts the program warm by itself, with its retained `total` kept and `scans` from zero.
/// The instance never writes over programmed bytes without erasing them. Catches a scan that never
/// reaches the host's image, a beat taken from anything but `monotonic_ns`, retained values lost at
/// a boot, and a store that breaks the storage's erase rule.
#[test]
fn an_installed_program_scans_the_hosts_image_and_keeps_its_retained_values() {
    let module = compiled();
    let (_, container) = Project::new("scan", PROGRAM, "simulated").build();
    let mut device = Device::boot(&module, new_storage(), 0, 1);
    device.install_and_start(&container);
    device.host().state_mut().inputs = 21_i16.to_le_bytes().to_vec();
    device.host().run_for(SECOND_NS / 10);

    let image = device.outputs();
    assert_eq!(image.len(), 12, "the output image ends with total_out");
    assert_eq!(image[0] & 1, 1, "lamp is TRUE");
    assert_eq!(word(&image, 2), 42, "doubled is level * 2");
    let scans = double(&image, 4);
    assert_eq!(double(&image, 8), scans, "total counts the same scans");

    device.host().state_mut().inputs = (-7_i16).to_le_bytes().to_vec();
    device.host().run_for(SECOND_NS);
    let image = device.outputs();
    assert_eq!(word(&image, 2), -14);
    assert_eq!(
        double(&image, 4) - scans,
        100,
        "a second holds 100 scans of 10 ms"
    );
    {
        let host = device.host();
        assert!(
            host.state().watchdog_ms.is_some(),
            "the program's cycle watchdog reached the host"
        );
        assert!(host.state().feeds > 0, "the instance feeds its watchdog");
    }

    let total = double(&device.outputs(), 8);
    device.request("shutdown", None);
    device.host().run_for(SECOND_NS / 10);
    assert_eq!(device.state(), "stopped");
    let (safe_image, safe) = device
        .host()
        .state()
        .outputs
        .clone()
        .expect("the safe state");
    assert!(safe, "the stop wrote the safe state");
    assert_eq!(safe_image[0] & 1, 0, "the safe state sets %QX0.0 FALSE");

    let mut device = Device::attach(device.into_host().reboot(0, 2));
    // The first pass of a boot starts the installed program warm (NX-19, `trust_boot`).
    device.host().poll();
    assert_eq!(device.state(), "running");
    let image = device.outputs();
    assert_eq!(
        double(&image, 8),
        total + 1,
        "the retained total continues after the boot"
    );
    assert_eq!(
        double(&image, 4),
        1,
        "scans is not retained: its first scan makes it 1"
    );
    assert_eq!(
        device.host().state().overwrites,
        0,
        "every store wrote erased bytes"
    );
}

/// Specification 44 NX-18 and specification 34 §11.3: an online change binds the new program's
/// module beside the running one, keeps the program's values and releases the old module's slots
/// once the new program runs. Catches a change that restarts the program's values, and slots that
/// stay bound after their program is gone.
#[test]
fn an_online_change_binds_the_new_module_and_releases_the_old() {
    let module = compiled();
    let (_, container) = Project::new("before", PROGRAM, "simulated").build();
    let (changed, _) = Project::new(
        "after",
        &PROGRAM.replace("doubled := level * 2;", "doubled := level * 3;"),
        "simulated",
    )
    .build();
    let mut device = Device::boot(&module, new_storage(), 0, 1);
    device.install_and_start(&container);
    device.host().state_mut().inputs = 5_i16.to_le_bytes().to_vec();
    device.host().run_for(SECOND_NS / 2);
    let before = device.outputs();
    assert_eq!(word(&before, 2), 10);

    let transfer = device.upload(&changed);
    device.request("bytecode.reload", Some(json!({"transfer": transfer})));
    device.host().run_for(SECOND_NS / 10);
    let after = device.outputs();
    assert_eq!(word(&after, 2), 15, "the changed program runs");
    assert!(
        double(&after, 4) > double(&before, 4),
        "scans kept its value across the change: {} then {}",
        double(&before, 4),
        double(&after, 4)
    );
    let host = device.host();
    let bound = &host.state().bound;
    let (running, released) = bound.split_last().expect("the running program's module");
    assert!(
        !running.released,
        "the running program's module stays bound"
    );
    assert!(
        !released.is_empty(),
        "the old program's module was bound before it"
    );
    assert!(
        released.iter().all(|old| old.released),
        "every module of a program that is gone was released: {bound:?}"
    );
    assert!(
        released
            .iter()
            .all(|old| old.slots.end <= running.slots.start),
        "the new module took slots of its own: {bound:?}"
    );
}

/// Specification 44 NX-18 and NX-19, specification 34 STATE-08: a stopped program stays bound, and
/// a `restart` that finds a newer program installed drops the stopped one, whose module and slots
/// the host releases, before it loads the newer one; the host binds the newer module in the slots
/// that the stopped one released, and the newer program scans there. Catches an instance that
/// still calls through a released slot, which a host that takes released slots first fills with
/// another module's function, and a host that leaves released slots unused.
#[test]
fn a_program_installed_in_place_of_a_stopped_one_runs_in_the_slots_it_released() {
    let module = compiled();
    let (_, first) = Project::new("first", PROGRAM, "simulated").build();
    let (_, second) = Project::new(
        "second",
        &PROGRAM.replace("doubled := level * 2;", "doubled := level * 3;"),
        "simulated",
    )
    .build();
    let mut device = Device::boot(&module, new_storage(), 0, 1);
    device.install_and_start(&first);
    device.host().state_mut().inputs = 5_i16.to_le_bytes().to_vec();
    device.host().run_for(SECOND_NS / 10);
    assert_eq!(word(&device.outputs(), 2), 10, "doubled is level * 2");

    device.request("shutdown", None);
    for _ in 0..50 {
        if device.state() == "stopped" {
            break;
        }
        device.host().run_for(SECOND_NS / 100);
    }
    assert_eq!(device.state(), "stopped", "the shutdown stops the program");
    let released: Vec<bool> = device
        .host()
        .state()
        .bound
        .iter()
        .map(|bound| bound.released)
        .collect();
    assert_eq!(released, [false], "the stopped program stays bound");
    device.install_and_start(&second);
    device.host().run_for(SECOND_NS / 10);
    assert_eq!(word(&device.outputs(), 2), 15, "the newer program scans");

    let host = device.host();
    let bound = &host.state().bound;
    let [stopped, running] = bound.as_slice() else {
        panic!("the stopped program's module, then the newer one's: {bound:?}");
    };
    assert!(
        stopped.released && !running.released,
        "the stopped program's module was released and the newer one is bound: {bound:?}"
    );
    assert_eq!(
        running.slots, stopped.slots,
        "the newer module took the slots that the stopped one released: {bound:?}"
    );
}

/// Specification 44 NX-17 and specification 34 ARCH-13: the host's process image replaces
/// `simulated`, and a program whose project uses another driver does not start; `status` says
/// which driver the WebAssembly host does not carry out. Catches a host that runs such a program
/// with its I/O silently missing.
#[test]
fn a_program_whose_driver_the_host_does_not_carry_out_does_not_start() {
    let module = compiled();
    let (_, container) = Project::new("loopback", PROGRAM, "loopback").build();
    let mut device = Device::boot(&module, new_storage(), 0, 1);
    let transfer = device.upload(&container);
    device.request("program.install", Some(json!({"transfer": transfer})));
    let refused = device
        .client
        .exchange("restart", Some(json!({"mode": "cold"})))
        .expect("a reply");
    let status = device.request("status", None);
    assert_ne!(status["state"], "running", "{refused}");
    let text = format!("{refused} {status}");
    assert!(
        text.contains(
            "the installed application uses the loopback driver, which the WebAssembly host does not carry out"
        ),
        "{text}"
    );
}

/// Specification 44 NX-19 and specification 46 §6.1: `trust_simulation` before the first
/// `trust_poll` runs the program on simulation time, a scan due every cycle interval divided by the
/// speed, so a 10 ms task at speed 2 scans 200 times in a second of the host's clock; a speed
/// outside 1 to 100, or a call after the first poll, is refused. Catches a speed the loop ignores
/// and a simulation switched on under a running schedule.
#[test]
fn simulation_scans_on_scaled_time() {
    let module = compiled();
    let (_, container) = Project::new("simulation", PROGRAM, "simulated").build();
    let mut host = Host::boot(&module, new_storage(), 0, 1);
    assert!(host.simulation(0) < 0, "speed 0 is refused");
    assert!(host.simulation(101) < 0, "speed 101 is refused");
    assert_eq!(host.simulation(2), 0);
    host.poll();
    assert!(
        host.simulation(3) < 0,
        "a call after the first poll is refused"
    );
    let mut device = Device::attach(host);
    device.install_and_start(&container);
    device.host().run_for(SECOND_NS / 10);
    let scans = double(&device.outputs(), 4);
    device.host().run_for(SECOND_NS);
    assert_eq!(double(&device.outputs(), 4) - scans, 200);
}

/// Specification 48 RU-82 and specification 44 §4.4: a project with Rust POUs builds for the
/// WebAssembly target, and its module runs in the instance as a Structured Text program's does. The
/// Rust function block keeps its count in its instance from scan to scan, and the Rust function
/// returns its result: after n scans the count is n and `TRIPLED` gives 3n. Catches a build that
/// refuses the crate or leaves it out, a module the instance cannot bind, and a block whose count
/// does not live in the program's instance (a count that starts again at each scan).
#[test]
fn a_program_with_rust_pous_runs_in_the_instance() {
    let module = compiled();
    let (_, container) = Project::new("rust-pous", RUST_PROGRAM, "simulated")
        .with_crate(RUST_POUS)
        .build();
    let mut device = Device::boot(&module, new_storage(), 0, 1);
    device.install_and_start(&container);
    device.host().run_for(SECOND_NS / 10);
    let image = device.outputs();
    let scans = double(&image, 0);
    assert!(
        scans >= 10,
        "a tenth of a second holds ten scans of 10 ms: {scans}"
    );
    assert_eq!(
        double(&image, 4),
        scans,
        "the counter counts each scan's call"
    );
    assert_eq!(
        double(&image, 8),
        3 * scans,
        "TRIPLED returns three times the count"
    );
    // The build takes the two tables, which the linker joins into one segment of data, for no
    // `static` that changes (specification 48 RU-13), and the instance reads them where its host
    // placed them.
    let speed = [700, 1900, 400, 8800, 2300][(scans % 5) as usize];
    let letter = [116, 114, 117, 115, 116, 80, 76][(scans % 7) as usize];
    assert_eq!(
        double(&image, 12),
        speed + letter,
        "TABLED adds an entry of each table"
    );
}
