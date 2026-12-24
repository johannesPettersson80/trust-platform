//! A library's Rust code from its project folder to a computer's resource (specification 44 §8.11;
//! specification 52 RC-10): built with the program that selects the library, loaded, and run by the scan
//! thread and the communication worker that trust-runtime runs a program with; through a stop, a fault, a
//! restart, an online change and a debugger's hold.
//!
//! The library is `library_code_support::pulse`. Its counter counts each exchange in which it is active.
//! The exchange comes before the program's tasks (NX-26), so the one of cycle 1 sees `Active` FALSE and
//! that of each later cycle TRUE: after `Scans` cycles `Count` is `Scans` - 1. Each exchange asks for the
//! operation once, so at most `Scans` - 1 calls of it can show in the cycle `Scans`. The program checks
//! both in every cycle, before it calls the block, and counts in `Wrong` the cycles in which they do not
//! hold.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`, with cargo and the SDK's
//! sources.

mod library_code_support;

use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration as WallDuration, Instant};

use library_code_support::{build, pulse};
use trust_runtime::debug::{DebugControl, RuntimeEvent};
use trust_runtime::error::RuntimeError;
use trust_runtime::native::Target;
use trust_runtime::scheduler::{
    ReloadClaim, ResourceCommand, ResourceHandle, ResourceRunner, ResourceState, StdClock,
};
use trust_runtime::value::{Duration, Value};
use trust_runtime::{CompiledRuntime, RestartMode};
use trust_runtime_core::fault::{FaultSite, LibraryPart};
use trust_runtime_services::live_values::io_requests::IoSnapshotRead;
use trust_runtime_services::protocol::ControlRequest;

const WAIT: WallDuration = WallDuration::from_secs(20);

/// The program after `changes` online changes, each of which adds a global that holds its number.
fn program(changes: u32) -> String {
    let added: String = (1..=changes)
        .map(|change| format!("    Change{change} : INT := {change};\n"))
        .collect();
    format!(
        "VAR_GLOBAL
    Scans : UDINT;
    Wrong : UDINT;
    Jump : UDINT;
    Fails : BOOL;
    Mark : BOOL;
{added}END_VAR

PROGRAM Main
VAR
    First : Pulse.Counter;
    Still : Pulse.Counter;
    Text : Pulse.Writer;
    Bytes : ARRAY[0..7] OF BYTE;
    Timed : UDINT;
END_VAR
Scans := Scans + 1;
IF First.Count + 1 <> Scans OR First.Worked > First.Count OR Still.Count <> 0 THEN
    Wrong := Wrong + 1;
END_IF;
IF First.Timed - Timed > Jump THEN
    Jump := First.Timed - Timed;
END_IF;
Timed := First.Timed;
First(Active := TRUE, Fail := Fails);
Still(Active := FALSE);
Text(Send := TRUE, Text := Bytes);
END_PROGRAM

CONFIGURATION Plant
RESOURCE Station ON PLC
    TASK Fast (INTERVAL := T#2ms, PRIORITY := 1);
    PROGRAM Line WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
"
    )
}

/// The image of the program after `changes` online changes with version `version` of the library; none
/// with a toolchain that builds no crate.
fn image(version: u32, changes: u32) -> Option<Vec<u8>> {
    let root = pulse::project("library-journey", version, &program(changes));
    let host = Target::this_cpu().expect("a computer target");
    let built = build(&root, host)?;
    Some(
        built
            .unwrap_or_else(|error| panic!("the project builds: {error}"))
            .image,
    )
}

/// The program on a computer's resource.
struct Line {
    handle: ResourceHandle<StdClock>,
    debug: DebugControl,
    restart: Arc<Mutex<Option<RestartMode>>>,
}

impl Line {
    fn start(image: Vec<u8>) -> Self {
        let mut runtime = CompiledRuntime::load(image, "Station").expect("the image loads");
        let debug = DebugControl::new();
        runtime.set_debug_control(debug.clone());
        let restart = Arc::new(Mutex::new(None));
        let handle = ResourceRunner::new(runtime, StdClock::new(), Duration::from_millis(2))
            .with_restart_signal(Arc::clone(&restart))
            .spawn("library-journey")
            .expect("the resource starts");
        Self {
            handle,
            debug,
            restart,
        }
    }

    /// Waits until `done` holds.
    fn wait(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + WAIT;
        while !done(self) {
            assert!(
                Instant::now() < deadline,
                "{what}: {:?}, {:?}",
                self.handle.state(),
                self.handle.last_error()
            );
            thread::sleep(WallDuration::from_millis(1));
        }
    }

    /// The values of `paths` after one cycle; none before the first.
    fn values<const N: usize>(&self, paths: [&str; N]) -> Option<[Value; N]> {
        let paths = paths.map(str::to_owned);
        let read = self.handle.control().read_variables(&paths).ok()?;
        let values: Vec<Value> = read.values.into_iter().map(|(_, value)| value).collect();
        values.try_into().ok()
    }

    fn number(&self, path: &str) -> Option<u32> {
        match self.values([path]) {
            Some([Value::UDInt(number)]) => Some(number),
            _ => None,
        }
    }

    /// Waits until the program has run `more` cycles after `cycles`, and checks that the library's
    /// blocks held in every one what the head of this file works out.
    fn runs(&self, cycles: u32, more: u32) -> u32 {
        self.wait("the program runs", |line| {
            line.number("Scans")
                .is_some_and(|scans| scans >= cycles + more)
        });
        let read = self.values(["Scans", "Line.First.Count", "Wrong"]);
        let Some([Value::UDInt(scans), count, wrong]) = read else {
            panic!("the values read: {read:?}");
        };
        assert_eq!(count, Value::UDInt(scans - 1));
        assert_eq!(wrong, Value::UDInt(0));
        scans
    }

    /// [`Self::runs`] for five cycles from now on.
    fn goes_on(&self) {
        self.runs(self.number("Scans").expect("the cycles so far"), 5);
    }

    fn change(&self, image: Vec<u8>) -> Result<(), RuntimeError> {
        let (sender, answer) = mpsc::channel();
        self.handle
            .control()
            .send_command(ResourceCommand::ReloadBytecode {
                bytes: image,
                claim: ReloadClaim::default(),
                respond_to: sender,
            })
            .expect("the change is asked for");
        answer.recv_timeout(WAIT).expect("the change is answered")
    }

    fn restart(&self) {
        *self.restart.lock().expect("the restart signal") = Some(RestartMode::Warm);
        self.wait("the program starts again", |line| {
            line.restart.lock().expect("the restart signal").is_none()
                && line.handle.state() == ResourceState::Running
        });
    }

    fn end(mut self) {
        self.handle.stop();
        self.handle.join().expect("the scan thread ends");
    }
}

/// NX-24, NX-26 and NX-27: the library's code reads and writes the members of the program's own blocks,
/// each instance has its own record, its operation runs beside the cycles, and a block's text reaches the
/// variable that the program connected. Catches blocks that stay as Structured Text left them, an
/// exchange after the tasks, one that runs twice or not in every cycle, records that two blocks share,
/// and an operation that is never called.
#[test]
fn a_librarys_blocks_work_in_a_running_program() {
    let Some(image) = image(1, 0) else {
        return;
    };
    let line = Line::start(image);

    line.wait("the operation runs", |line| {
        line.number("Line.First.Worked")
            .is_some_and(|calls| calls >= 3)
    });
    line.runs(0, 20);

    let still = line.number("Line.Still.Worked");
    assert!(still.is_some_and(|calls| calls >= 3), "{still:?}");
    let bytes = line.values([
        "Line.Bytes[0]",
        "Line.Bytes[1]",
        "Line.Bytes[2]",
        "Line.Bytes[3]",
        "Line.Bytes[4]",
        "Line.Bytes[5]",
    ]);
    let written = [b'p', b'u', b'l', b's', b'e', 0].map(Value::Byte);
    assert_eq!(bytes, Some(written));
    line.end();
}

/// NX-29 and NX-32: a stop ends the run without a fault, and a restart begins one whose records are
/// zero. A fault of the exchange ends its cycle before the tasks, keeps what it says and names the
/// block, and the restart recovers from it. Worked by hand: the exchange that faults has counted nothing
/// for its cycle, and that cycle's tasks do not run, so the fault's count is `Scans` - 1. Catches records
/// that live on through a restart, also through one of the running program, a cycle that runs its tasks on
/// a faulted exchange, and a fault that does not say whose it is.
#[test]
fn a_stop_and_a_fault_end_the_run_and_a_restart_begins_another() {
    let Some(image) = image(1, 0) else {
        return;
    };
    let line = Line::start(image);
    line.runs(0, 5);

    let write = |global: &str| {
        line.debug
            .try_enqueue_global_write(global, Value::Bool(true))
            .expect("the write is queued");
    };
    let marked = |line: &Line| line.values(["Mark"]) == Some([Value::Bool(true)]);
    write("Mark");
    line.wait("the running program is marked", marked);
    line.restart();
    line.wait("another run has begun", |line| !marked(line));
    line.runs(0, 5);

    line.handle.stop_program();
    line.wait("the program stops", |line| {
        line.handle.state() == ResourceState::Stopped
    });
    assert_eq!(line.handle.last_error(), None);
    line.restart();
    line.runs(0, 5);

    write("Fails");
    line.wait("the program faults", |line| {
        line.handle.state() == ResourceState::Faulted
    });
    let scans = line.number("Scans").expect("the cycles so far");
    assert_eq!(
        line.handle.last_error(),
        Some(RuntimeError::RustFault {
            number: 7,
            first: i64::from(scans) - 1,
            second: 0,
        })
    );
    let events = line.debug.drain_runtime_events();
    let sites: Vec<FaultSite> = events
        .iter()
        .filter_map(|event| match event {
            RuntimeEvent::Fault { fault, .. } => Some(fault.site),
            _ => None,
        })
        .collect();
    let [FaultSite::Library {
        part: LibraryPart::Exchange,
        family: 0,
        instance: 0,
        ..
    }] = sites[..]
    else {
        panic!("the fault of the first counter's exchange: {sites:?}");
    };

    line.restart();
    line.runs(0, 5);
    assert_eq!(line.handle.last_error(), None);
    line.end();
}

/// NX-29: an online change keeps the records of the blocks that go on, copied when the library is the
/// same and converted when it has another version that converts from the running one, and it is refused
/// when that version does not; the running program then goes on as it was. The counts go on without a gap
/// through all of it. Catches records that begin again at a change, ones that a conversion mixes up, a
/// change that loses an exchange, and a refusal that stops the program.
#[test]
fn an_online_change_keeps_the_librarys_records() {
    let Some(first) = image(1, 0) else {
        return;
    };
    let line = Line::start(first);
    line.runs(0, 5);
    let changed = |version, changes| image(version, changes).expect("the changed program");
    let has = |line: &Line, change: i16| {
        line.values([format!("Change{change}").as_str()]) == Some([Value::Int(change)])
    };

    assert_eq!(line.change(changed(1, 1)), Ok(()));
    line.goes_on();
    assert!(has(&line, 1));

    let refused = line
        .change(changed(3, 2))
        .expect_err("version 3 converts from 2");
    assert_eq!(
        refused.to_string(),
        "invalid config 'the family 'pulses' of the library 'Pulse' refuses the change: \
         it does not convert its state from the version 1 to the version 3'"
    );
    line.goes_on();
    assert!(has(&line, 1) && !has(&line, 2));

    assert_eq!(line.change(changed(2, 2)), Ok(()));
    line.goes_on();
    assert!(has(&line, 2));

    assert_eq!(line.change(changed(3, 3)), Ok(()));
    line.goes_on();
    assert!(has(&line, 3));
    assert_eq!(line.handle.last_error(), None);
    line.end();
}

/// NX-27: the operation runs on while the debugger holds the program, and what it did shows at the next
/// exchange. The operation asks for its next call after a millisecond, so that a hold of half a second
/// leaves the cycle after it some hundred calls to show, or some thirty on Windows, whose waits last up
/// to 16 ms, where cycles of 2 ms show a few. A computer that is late with a cycle before the hold tells
/// nothing, and the hold is tried again. Catches connections that die at every breakpoint, since nobody
/// serves them.
#[test]
fn the_operation_runs_on_while_the_debugger_holds_the_program() {
    let Some(image) = image(1, 0) else {
        return;
    };
    let line = Line::start(image);
    line.runs(0, 5);
    let debugger = line.debug.compiled().expect("the program's debugger");

    let held = || {
        let state = ControlRequest {
            id: 1,
            r#type: "debug.state".into(),
            params: None,
            auth: None,
            request_id: None,
        };
        let answer = debugger.answer(&state, IoSnapshotRead::Missing);
        serde_json::to_value(answer).expect("an answer")["result"]["paused"] == true
    };

    let deadline = Instant::now() + WAIT;
    loop {
        line.debug
            .try_enqueue_global_write("Jump", Value::UDInt(0))
            .expect("the write is queued");
        line.goes_on();
        let before = line.number("Jump");
        debugger.pause();
        line.wait("the debugger holds the program", |_| held());
        thread::sleep(WallDuration::from_millis(500));
        assert!(held(), "the program is still held");
        debugger.resume();
        line.goes_on();
        let after = line.number("Jump");
        if before < Some(20) && after >= Some(20) {
            break;
        }
        assert!(Instant::now() < deadline, "{before:?}, then {after:?}");
    }
    line.end();
}
