//! An online change beside the cyclic links of a program (specification 11 §6.7.1): the points of an
//! S7, an EtherNet/IP, an ADS and an OPC UA client connection, each against a stand-in for its
//! device. One scenario holds for all four; each link adds its own words for a refusal. The MQTT
//! tag mappings have their own tests, beside their broker stand-in
//! (`io/mqtt/tests/program_tags.rs`). The recordings of the ADS and the OPC UA points stand here
//! too (specification 48 RU-59); those of S7 and EtherNet/IP beside their subsystems.
//!
//! A connection runs on a worker thread in real time, so a test scans until what it waits for
//! shows, within a deadline. The tests build programs, so they need the toolchain of specification
//! 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use trust_ads_core::{
    AdsDataTypeDescriptor, IecDataType, PointQuality, SymbolDescriptor, SymbolFlag,
};
use trust_enip::logix::{code, DataType};
use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};
use trust_runtime_core::trace::{encode, Change, ChangeKind, ChangeSource, IoArea, Trace};

use crate::ads::{
    parse_ads_toml, AdsDeviceState, AdsHandleRequest, AdsNotificationSample, AdsReadResult,
    AdsResolvedHandle, AdsSubscribeRequest, AdsSubscription, AdsTransport, AdsTransportError,
    AdsWriteRequest, MockAdsTransport,
};
use crate::debug::DebugControl;
use crate::enip::{fake::Controller, parse_enip_toml};
use crate::harness::TestHarness;
use crate::io::IoAddress;
use crate::opcua::{
    map_point_value, opcua_client_now_ms, parse_opcua_client_toml, value_from_opcua_variant,
    OpcUaClientBridgeError, OpcUaClientConnectionConfig, OpcUaClientConnectionState,
    OpcUaClientEventSink, OpcUaClientPointConfig, OpcUaClientSample, OpcUaClientSessionInfo,
    OpcUaClientTransport, OpcUaVariant, OpcUaWriteAnswers,
};
use crate::runtime::{ended_trace, record_cycles, RestartMode};
use crate::s7::fake::{Behaviour, FakeCpu, DATA_BLOCK};
use crate::s7::parse_s7_toml;
use crate::value::{Duration as PlcTime, Value};

mod failed_save;
mod points_by_type;
mod read_and_written;
mod unfit_points;

const ALARM: &str = include_str!("../../../../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../../../../libraries/comm/src/comm.st");
const S7: &str = include_str!("../../../../../../libraries/comm/src/s7.st");

/// The enumeration of an ADS point's quality, which a project declares itself.
const ADS_QUALITY: &str =
    "TYPE ADS_QUALITY : (Stale := 0, Good := 1, Error := 2); END_TYPE\nTYPE Pair : STRUCT a, b : \
     INT; END_STRUCT END_TYPE\n";

/// How long a test waits for a link's worker and the scans.
const WAIT: Duration = Duration::from_secs(20);

/// Runs `Main` as `P1`, every 10 ms.
const CONFIG: &str = "
CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";

/// The globals that the points of every link bind: `speed`, which the device gives, and `setpoint`,
/// which the program gives the device.
const GLOBALS: &str = "speed : DINT; setpoint : DINT;";

/// The program: it shows `speed` at an output and gives the device a multiple of it.
fn program(globals: &str, body: &str) -> String {
    format!(
        "{ADS_QUALITY}VAR_GLOBAL {globals} END_VAR\nPROGRAM Main\nVAR shown AT %QD0 : DINT; \
         END_VAR\n{body}\nEND_PROGRAM\n{CONFIG}"
    )
}

/// The statements of [`program`] that set the setpoint to `factor` times the speed.
fn times(factor: i32) -> String {
    format!("shown := speed; setpoint := speed * {factor};")
}

/// A program whose `speed` and `setpoint` are points of one link to a stand-in device.
struct Linked {
    harness: TestHarness,
    /// The libraries whose types the program uses.
    libraries: &'static [&'static str],
    /// Makes a value the device's speed.
    give: Box<dyn Fn(i32)>,
    /// The setpoint that the device was given last.
    taken: Box<dyn Fn() -> Option<i32>>,
}

impl Linked {
    /// The program with `libraries`, whose link `connect` starts.
    fn start(
        libraries: &'static [&'static str],
        connect: impl FnOnce(&mut TestHarness),
        give: impl Fn(i32) + 'static,
        taken: impl Fn() -> Option<i32> + 'static,
    ) -> Self {
        let mut harness = TestHarness::from_sources(&with(libraries, &program(GLOBALS, &times(2))))
            .expect("the program builds");
        connect(&mut harness);
        Self {
            harness,
            libraries,
            give: Box::new(give),
            taken: Box::new(taken),
        }
    }

    /// Changes the running program online to the one of `globals` and `body`.
    fn change(&mut self, globals: &str, body: &str) -> Result<(), String> {
        self.harness
            .reload_sources(&with(self.libraries, &program(globals, body)))
            .map_err(|error| error.to_string())
    }

    /// One scan, 10 ms after the last, which must not fault.
    fn scan(&mut self) {
        self.harness.advance_time(PlcTime::from_millis(10));
        assert_eq!(self.harness.cycle().errors, []);
        thread::sleep(Duration::from_millis(5));
    }

    /// Scans until `done`, or fails with `what` after [`WAIT`].
    fn scan_until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + WAIT;
        while !done(self) {
            assert!(Instant::now() < deadline, "no {what} within {WAIT:?}");
            self.scan();
        }
    }

    /// The program's global `name`.
    fn global(&self, name: &str) -> Value {
        self.harness
            .runtime()
            .read_global(name)
            .expect("the program declares the global")
    }

    /// The device gives the speed `speed`, and the program shows it and gives `setpoint` back.
    fn exchanges(&mut self, speed: i32, setpoint: i32) {
        (self.give)(speed);
        self.scan_until(&format!("speed {speed}"), |rig| {
            rig.harness.get_output("P1.shown") == Some(Value::DInt(speed))
        });
        self.scan_until(&format!("setpoint {setpoint}"), |rig| {
            (rig.taken)() == Some(setpoint)
        });
    }

    /// The scenario of this file. A change that drops a point's global, gives it a type that the
    /// point does not take, or makes the one that the device fills a constant is refused with the
    /// runtime's words and the link's own: `refusals` lists
    /// the globals of each changed program, its statements and those words. The running program goes
    /// on with its exchange after each refusal: 10 and the double, 11 and the double and so on. A
    /// change that fits is taken, and the link goes on with the changed program: the setpoint is
    /// three times the speed.
    fn a_change_is_checked_and_the_link_goes_on(&mut self, refusals: &[(&str, &str, &str)]) {
        self.exchanges(10, 20);
        for (speed, (globals, body, words)) in (11..).zip(refusals) {
            let refusal = self
                .change(globals, body)
                .expect_err("the change is refused");
            assert!(
                refusal.contains(&format!(
                    "the changed program does not fit the runtime's links: {words}"
                )),
                "{refusal}"
            );
            self.exchanges(speed, 2 * speed);
        }
        self.change(GLOBALS, &times(3)).expect("the change fits");
        self.exchanges(30, 90);
    }

    /// A change declares `speed_quality`, of the type `quality`, and the link fills it from then on:
    /// the member `Good` = 1 while the device answers, also after a cold restart, which sets it to
    /// its first member. A constant of that name refuses the change. The next change drops the
    /// quality, and the exchange goes on without a fault.
    fn a_change_declares_and_drops_a_quality(&mut self, quality: &str) {
        self.exchanges(10, 20);
        let refusal = self
            .change(
                &format!("{GLOBALS} END_VAR VAR_GLOBAL CONSTANT speed_quality : {quality};"),
                &times(3),
            )
            .expect_err("a quality is no constant");
        assert!(
            refusal.contains("'speed_quality' is a constant, which a link cannot fill"),
            "{refusal}"
        );
        self.change(&format!("{GLOBALS} speed_quality : {quality};"), &times(3))
            .expect("the change fits");
        self.exchanges(12, 36);
        let good = |rig: &Self| matches!(rig.global("speed_quality"), Value::Enum(value) if value.numeric_value() == 1);
        self.scan_until("the quality Good", good);
        self.harness
            .runtime_mut()
            .restart(RestartMode::Cold)
            .expect("the program starts again");
        assert!(!good(self), "a cold restart sets the first member");
        self.scan_until("the quality Good after a cold restart", good);
        self.change(GLOBALS, &times(4)).expect("the change fits");
        self.exchanges(13, 52);
    }

    /// A recording of 60 scans from the first one on, in which the device's speed of 10 arrives.
    fn recorded(&mut self) -> Trace {
        (self.give)(10);
        let traces = record_cycles(self.harness.runtime_mut(), 60);
        for _ in 0..60 {
            self.scan();
        }
        assert_eq!(
            self.harness.get_output("P1.shown"),
            Some(Value::DInt(10)),
            "the speed arrived within the recording"
        );
        ended_trace(&traces)
    }
}

/// `source` after `libraries`.
fn with<'a>(libraries: &[&'a str], source: &'a str) -> Vec<&'a str> {
    libraries.iter().copied().chain([source]).collect()
}

/// An S7 connection `press1` to a CPU stand-in: the speed at DB10.DBD4, the setpoint at DB10.DBD8,
/// each a DINT, big-endian.
fn s7() -> Linked {
    let cpu = Arc::new(FakeCpu::start(Behaviour::default()));
    cpu.set(DATA_BLOCK, 10, &[0; 12]);
    let (port, giving, taking) = (cpu.port(), Arc::clone(&cpu), cpu);
    Linked::start(
        &[ALARM, COMM, S7],
        |harness| {
            let entry: ConnectEntry = format!("127.0.0.1:{port}").parse().expect("an entry");
            let runtime = harness.runtime_mut();
            runtime.set_socket_allow_list(SocketAllowList::new(vec![entry], Vec::new()));
            let config = parse_s7_toml(&format!(
                "[[connections]]\nname = \"press1\"\nhost = \"127.0.0.1\"\nport = {port}\nslot = 1\n\
                 cycle_ms = 10\ntimeout_ms = 500\nretry_ms = 100\n\
                 [[connections.points]]\nvar = \"speed\"\naddress = \"DB10.DBD4\"\ntype = \"DINT\"\n\
                 [[connections.points]]\nvar = \"setpoint\"\naddress = \"DB10.DBD8\"\n\
                 type = \"DINT\"\naccess = \"write\"\n"
            ))
            .expect("an s7.toml");
            runtime
                .start_s7_connections(&config)
                .expect("the points bind the globals");
        },
        move |speed| {
            let mut block = giving.get(DATA_BLOCK, 10);
            block[4..8].copy_from_slice(&speed.to_be_bytes());
            giving.set(DATA_BLOCK, 10, &block);
        },
        move || {
            let block = taking.get(DATA_BLOCK, 10);
            Some(i32::from_be_bytes(
                block[8..12].try_into().expect("4 bytes"),
            ))
        },
    )
}

/// An EtherNet/IP connection `line1` to a controller stand-in: the tags `Speed` and `Setpoint`,
/// each a DINT, little-endian.
fn enip() -> Linked {
    let controller = Arc::new(Controller::start(0));
    let dint = || DataType::Atomic(code::DINT);
    controller.add("Speed", dint(), 4, vec![0; 4], true);
    controller.add("Setpoint", dint(), 4, vec![0; 4], true);
    let (port, giving, taking) = (controller.port(), Arc::clone(&controller), controller);
    Linked::start(
        &[ALARM, COMM],
        |harness| {
            let config = parse_enip_toml(&format!(
                "[[connections]]\nname = \"line1\"\nhost = \"127.0.0.1\"\nport = {port}\n\
                 cycle_ms = 10\nretry_ms = 100\n\
                 [[connections.points]]\nvar = \"speed\"\ntag = \"Speed\"\naccess = \"read\"\n\
                 [[connections.points]]\nvar = \"setpoint\"\ntag = \"Setpoint\"\naccess = \"write\"\n"
            ))
            .expect("an enip.toml");
            harness
                .runtime_mut()
                .start_enip_connection(&config.connections[0])
                .expect("the points bind the globals");
        },
        move |speed| giving.set_bytes("Speed", speed.to_le_bytes().to_vec()),
        move || {
            let bytes = taking.bytes("Setpoint")?;
            Some(i32::from_le_bytes(bytes.try_into().ok()?))
        },
    )
}

/// Values by the names of their points.
type Values = Arc<Mutex<BTreeMap<String, Value>>>;

/// The ADS mock with the values that the device holds now, those that it was given last, and how many
/// it was given.
struct AdsDevice {
    mock: MockAdsTransport,
    values: Values,
    given: Values,
    writes: Arc<AtomicUsize>,
}

impl AdsDevice {
    fn new(symbols: Vec<SymbolDescriptor>) -> Self {
        Self {
            mock: MockAdsTransport::new(symbols),
            values: Values::default(),
            given: Values::default(),
            writes: Arc::default(),
        }
    }
}

impl AdsTransport for AdsDevice {
    fn connect(&mut self) -> Result<(), AdsTransportError> {
        self.mock.connect()
    }

    fn disconnect(&mut self) -> Result<(), AdsTransportError> {
        self.mock.disconnect()
    }

    fn read_state(&mut self) -> Result<AdsDeviceState, AdsTransportError> {
        self.mock.read_state()
    }

    fn upload_symbol_table(&mut self) -> Result<Vec<SymbolDescriptor>, AdsTransportError> {
        self.mock.upload_symbol_table()
    }

    fn resolve_handles(
        &mut self,
        requests: &[AdsHandleRequest],
    ) -> Result<Vec<AdsResolvedHandle>, AdsTransportError> {
        self.mock.resolve_handles(requests)
    }

    fn sumup_read(
        &mut self,
        handles: &[AdsResolvedHandle],
    ) -> Result<Vec<AdsReadResult>, AdsTransportError> {
        for (point, value) in &*self.values.lock().expect("the values") {
            self.mock
                .set_value(point, value.clone(), PointQuality::good(10));
        }
        self.mock.sumup_read(handles)
    }

    fn sumup_write(
        &mut self,
        writes: &[AdsWriteRequest],
    ) -> Result<Vec<PointQuality>, AdsTransportError> {
        for write in writes {
            for values in [&self.values, &self.given] {
                let (point, value) = (write.handle.point_name.clone(), write.value.clone());
                values.lock().expect("the values").insert(point, value);
            }
            self.writes.fetch_add(1, Ordering::SeqCst);
        }
        self.mock.sumup_write(writes)
    }

    fn subscribe(
        &mut self,
        request: AdsSubscribeRequest,
    ) -> Result<AdsSubscription, AdsTransportError> {
        self.mock.subscribe(request)
    }

    fn drain_notifications(&mut self) -> Result<Vec<AdsNotificationSample>, AdsTransportError> {
        self.mock.drain_notifications()
    }

    fn symbol_version(&mut self) -> Result<u32, AdsTransportError> {
        self.mock.symbol_version()
    }
}

/// The device's symbol `name`, a DINT that every client may read and write.
fn dint_symbol(name: &str, offset: u32) -> SymbolDescriptor {
    let dint = AdsDataTypeDescriptor::scalar("DINT", IecDataType::Dint);
    SymbolDescriptor::new(name, dint, 0x4020, offset, 4)
        .with_flag(SymbolFlag::Read)
        .with_flag(SymbolFlag::Write)
}

/// An ADS connection `line1` to a device whose symbols `MAIN.Speed` and `MAIN.Setpoint` are DINTs.
fn ads() -> Linked {
    let give = move |values: &Values, speed| {
        let speed = Value::DInt(speed);
        values
            .lock()
            .expect("the values")
            .insert("speed".into(), speed);
    };
    let symbols = [("MAIN.Speed", 0), ("MAIN.Setpoint", 4)];
    let device = AdsDevice::new(symbols.map(|(name, at)| dint_symbol(name, at)).to_vec());
    let (values, given) = (Arc::clone(&device.values), Arc::clone(&device.given));
    give(&values, 0);
    Linked::start(
        &[],
        |harness| {
            let config = parse_ads_toml(
                "[[connections]]\nname = \"line1\"\ntarget_net_id = \"5.23.91.12.1.1\"\n\
                 host = \"192.168.10.5\"\nams_port = 851\ntransport = \"plain\"\n\
                 insecure_transport = true\n\
                 [[connections.points]]\nsymbol = \"MAIN.Speed\"\nvar = \"speed\"\ntype = \"DINT\"\n\
                 [[connections.points]]\nsymbol = \"MAIN.Setpoint\"\nvar = \"setpoint\"\n\
                 type = \"DINT\"\naccess = \"write\"\n",
            )
            .expect("an ads.toml");
            harness
                .runtime_mut()
                .start_ads_connection(&config.connections[0], device, Duration::from_millis(1))
                .expect("the points bind the globals");
        },
        move |speed| give(&values, speed),
        move || dint(&given, "setpoint"),
    )
}

/// The DINT that `values` holds for `point`.
fn dint(values: &Values, point: &str) -> Option<i32> {
    match values.lock().expect("the values").get(point) {
        Some(Value::DInt(value)) => Some(*value),
        _ => None,
    }
}

/// How long after a write the server samples and reports the written node.
const REPORTED_AFTER: Duration = Duration::from_millis(30);

/// An OPC UA server with one client: the subscription to which it reports, the values that it has to
/// report, those that it was given last, also as its nodes hold them, and when it reports each value
/// that it was given.
#[derive(Default)]
struct OpcUaNodes {
    subscription: Mutex<Option<OpcUaClientEventSink>>,
    samples: Values,
    given: Values,
    held: Mutex<BTreeMap<String, OpcUaVariant>>,
    written: Mutex<Vec<(Instant, String, Value)>>,
    writes: AtomicUsize,
}

/// The client's connection to an [`OpcUaNodes`].
struct OpcUaServer(Arc<OpcUaNodes>);

impl OpcUaClientTransport for OpcUaServer {
    fn connect(
        &mut self,
        connection: &OpcUaClientConnectionConfig,
        _sink: OpcUaClientEventSink,
    ) -> Result<OpcUaClientSessionInfo, OpcUaClientBridgeError> {
        Ok(OpcUaClientSessionInfo {
            requested_timeout_ms: connection.timeout_ms,
            revised_timeout_ms: Some(connection.timeout_ms),
            recovery_detail: None,
        })
    }

    fn subscribe_read_points(
        &mut self,
        _points: &[OpcUaClientPointConfig],
        sink: OpcUaClientEventSink,
    ) -> Result<(), OpcUaClientBridgeError> {
        *self.0.subscription.lock().expect("the subscription") = Some(sink);
        Ok(())
    }

    fn write_values(
        &mut self,
        values: &[(OpcUaClientPointConfig, Value)],
    ) -> Result<OpcUaWriteAnswers, OpcUaClientBridgeError> {
        let mut given = self.0.given.lock().expect("the values");
        for (point, value) in values {
            given.insert(point.var.to_string(), value.clone());
            let node = map_point_value(point.data_type, value).expect("a value of a node");
            let sample = value_from_opcua_variant(point.data_type, node.value.clone());
            let sample = sample.expect("a node's value is one of its point's type");
            self.0.written.lock().expect("the values").push((
                Instant::now() + REPORTED_AFTER,
                point.var.to_string(),
                sample,
            ));
            self.0.writes.fetch_add(1, Ordering::SeqCst);
            let mut held = self.0.held.lock().expect("the nodes");
            held.insert(point.var.to_string(), node.value);
        }
        Ok(vec![Ok(()); values.len()])
    }

    fn sampling_interval_ms(&self) -> u64 {
        // The server's thread may be late by as much again.
        2 * u64::try_from(REPORTED_AFTER.as_millis()).expect("milliseconds")
    }

    fn disconnect(&mut self) -> Result<(), OpcUaClientBridgeError> {
        Ok(())
    }
}

/// Reports the subscription's heartbeat and each new value of a point of `points` every 5 ms, as a
/// server does, until nothing holds the server any more.
fn report(server: &Arc<OpcUaNodes>, points: Vec<OpcUaClientPointConfig>) {
    let server = Arc::downgrade(server);
    let turn = move |nodes: &OpcUaNodes| {
        let subscription = nodes.subscription.lock().expect("the subscription");
        let Some(subscription) = &*subscription else {
            return;
        };
        let mut samples = std::mem::take(&mut *nodes.samples.lock().expect("the values"));
        let mut written = nodes.written.lock().expect("the values");
        for (_, var, value) in written.extract_if(.., |(due, ..)| *due <= Instant::now()) {
            samples.insert(var, value);
        }
        drop(written);
        let _ = subscription.publish_heartbeat(opcua_client_now_ms());
        for (var, value) in samples {
            let point = points
                .iter()
                .find(|point| point.var == var)
                .expect("the value's point");
            assert!(subscription.publish_sample(OpcUaClientSample {
                var: point.var.clone(),
                node_id: point.node_id.clone(),
                data_type: point.data_type,
                access: point.access,
                value: Some(value),
                state: OpcUaClientConnectionState::Connected,
                // Without a time of its own the sample is as new as the session.
                last_seen_ms: None,
                detail: "a sample".to_owned(),
            }));
        }
    };
    thread::spawn(move || {
        while let Some(server) = server.upgrade() {
            turn(&server);
            drop(server);
            thread::sleep(Duration::from_millis(5));
        }
    });
}

/// Starts an OPC UA client connection `line1` of `harness`'s program to `server` and waits until it
/// has subscribed. Each of `points` names its global, its node, its type and its access.
fn connect_opcua(
    harness: &mut TestHarness,
    server: &Arc<OpcUaNodes>,
    points: &[(&str, u32, &str, &str)],
) {
    let config = parse_opcua_client_toml(&opcua_config(points)).expect("an opcua_client.toml");
    let connection = &config.connections[0];
    report(server, connection.points.clone());
    let transport = OpcUaServer(Arc::clone(server));
    harness
        .runtime_mut()
        .start_opcua_client_connection(connection, transport, Duration::from_millis(1))
        .expect("the points bind the globals");
    let deadline = Instant::now() + WAIT;
    while server
        .subscription
        .lock()
        .expect("the subscription")
        .is_none()
    {
        assert!(Instant::now() < deadline, "no subscription in {WAIT:?}");
        thread::sleep(Duration::from_millis(1));
    }
}

/// The `opcua_client.toml` of the connection `line1` with `points`: each point's variable, the number of its
/// node, its type and its access.
fn opcua_config(points: &[(&str, u32, &str, &str)]) -> String {
    let mut config = "[[connections]]\nname = \"line1\"\n\
         endpoint_url = \"opc.tcp://127.0.0.1:4840/trust\"\n\
         security_policy = \"none\"\nsecurity_mode = \"none\"\nauth = \"anonymous\"\n\
         trust_server_certificate = true\n"
        .to_owned();
    for (var, node, data_type, access) in points {
        config += &format!(
            "[[connections.points]]\nvar = \"{var}\"\nnode_id = \"ns=2;i={node}\"\n\
             type = \"{data_type}\"\naccess = \"{access}\"\n"
        );
    }
    config
}

/// An OPC UA client connection `line1`, already subscribed, to a server with the nodes 2 and 3, each
/// a DINT.
fn opcua() -> Linked {
    let server = Arc::new(OpcUaNodes::default());
    let (giving, taking) = (Arc::clone(&server), Arc::clone(&server));
    Linked::start(
        &[],
        |harness| {
            let points = [
                ("speed", 2, "dint", "read"),
                ("setpoint", 3, "dint", "read_write"),
            ];
            connect_opcua(harness, &server, &points);
        },
        move |speed| {
            let mut samples = giving.samples.lock().expect("the values");
            samples.insert("speed".into(), Value::DInt(speed));
        },
        move || dint(&taking.given, "setpoint"),
    )
}

/// The program without the global `speed`, and without the global `setpoint`.
const WITHOUT_SPEED: (&str, &str) = ("pace, setpoint : DINT;", "shown := pace;");
const WITHOUT_SETPOINT: (&str, &str) = ("speed, target : DINT;", "shown := speed;");

/// The program with the constant `speed`, which no device can give a value.
const CONSTANT_SPEED: (&str, &str) = (
    "setpoint : DINT; END_VAR VAR_GLOBAL CONSTANT speed : DINT := 5;",
    "shown := speed;",
);

/// Specification 11 §6.7.1 for the points of an S7 connection. Catches checklist G902: a change
/// that drops or retypes a point's global accepted, whose point then exchanges nothing without a
/// word, and with which the runtime does not start again.
#[test]
fn a_change_that_does_not_fit_the_s7_points_is_refused() {
    let place = "s7.toml: connection 'press1': point";
    s7().a_change_is_checked_and_the_link_goes_on(&[
        (
            WITHOUT_SPEED.0,
            WITHOUT_SPEED.1,
            &format!("{place} 'speed': the program declares no global 'speed'"),
        ),
        (
            WITHOUT_SETPOINT.0,
            WITHOUT_SETPOINT.1,
            &format!("{place} 'setpoint': the program declares no global 'setpoint'"),
        ),
        (
            "speed : REAL; setpoint : DINT;",
            "shown := 1;",
            &format!("{place} 'speed': the global 'speed' is REAL, and the point's type is DINT"),
        ),
        (
            CONSTANT_SPEED.0,
            CONSTANT_SPEED.1,
            &format!("{place} 'speed': 'speed' is a constant, which a link cannot fill"),
        ),
    ]);
}

/// Specification 11 §6.7.1 for the points of an EtherNet/IP connection, also of a type that a tag may
/// have but that lies otherwise over its bytes than the one with which the connection started: a
/// REAL in place of the DINT. Catches checklist G902, here also the running program stopped at its
/// next scan by `undefined variable`, and a tag exchanged with the wrong layout.
#[test]
fn a_change_that_does_not_fit_the_ethernet_ip_points_is_refused() {
    let place = "EtherNet/IP connection 'line1': point";
    enip().a_change_is_checked_and_the_link_goes_on(&[
        (
            WITHOUT_SPEED.0,
            WITHOUT_SPEED.1,
            &format!("{place} 'speed': the program declares no global named 'speed'"),
        ),
        (
            WITHOUT_SETPOINT.0,
            WITHOUT_SETPOINT.1,
            &format!("{place} 'setpoint': the program declares no global named 'setpoint'"),
        ),
        (
            "speed : REAL; setpoint : DINT;",
            "shown := 1;",
            &format!(
                "{place} 'speed': the type of 'speed' changes the layout of its tag, which the \
                 connection takes at its start: restart the runtime with the changed program"
            ),
        ),
        (
            CONSTANT_SPEED.0,
            CONSTANT_SPEED.1,
            &format!("{place} 'speed': 'speed' is a constant, which a link cannot fill"),
        ),
    ]);
}

/// Specification 11 §6.7.1 for the points of an ADS connection. Catches checklist G902, as for S7.
#[test]
fn a_change_that_does_not_fit_the_ads_points_is_refused() {
    let place = "ADS connection 'line1':";
    ads().a_change_is_checked_and_the_link_goes_on(&[
        (
            WITHOUT_SPEED.0,
            WITHOUT_SPEED.1,
            &format!("{place} failed to resolve declared global 'speed' for ADS binding"),
        ),
        (
            WITHOUT_SETPOINT.0,
            WITHOUT_SETPOINT.1,
            &format!("{place} failed to resolve declared global 'setpoint' for ADS binding"),
        ),
        (
            "speed : REAL; setpoint : DINT;",
            "shown := 1;",
            &format!("{place} ADS point 'speed' type mismatch: "),
        ),
        (
            CONSTANT_SPEED.0,
            CONSTANT_SPEED.1,
            &format!("{place} ADS read binding 'speed' is a constant, which a link cannot fill"),
        ),
    ]);
}

/// Specification 11 §6.7.1 for the points of an OPC UA client connection, also of a type whose
/// values no OPC UA point takes, a structure. Catches checklist G902, as for S7.
#[test]
fn a_change_that_does_not_fit_the_opc_ua_points_is_refused() {
    let place = "OPC UA client connection 'line1':";
    opcua().a_change_is_checked_and_the_link_goes_on(&[
        (
            WITHOUT_SPEED.0,
            WITHOUT_SPEED.1,
            &format!("{place} global 'speed' does not exist"),
        ),
        (
            WITHOUT_SETPOINT.0,
            WITHOUT_SETPOINT.1,
            &format!("{place} global 'setpoint' does not exist"),
        ),
        (
            "speed : REAL; setpoint : DINT;",
            "shown := 1;",
            &format!("{place} global 'speed' is REAL, but point expects DINT"),
        ),
        (
            "speed : Pair; setpoint : DINT;",
            "shown := 1;",
            &format!("{place} global 'speed' is Pair, whose values no OPC UA point takes"),
        ),
        (
            CONSTANT_SPEED.0,
            CONSTANT_SPEED.1,
            &format!("{place} global 'speed' is a constant, which a link cannot fill"),
        ),
    ]);
}

/// Specification 11 §6.7.1: a point's `<var>_quality` that a change declares is filled from the
/// commit on, one that a change drops is written no more, and one that would be a constant refuses
/// the change. It is filled before every scan (specification 50 §5 item 4, 51 §5 item 5), so it says
/// `Good` again after a cold restart. Catches a quality that stays at its initial value until a
/// restart, or from one on although the device answers, and a write into the dropped one, which
/// would stop the PLC.
#[test]
fn a_change_declares_and_drops_a_points_quality() {
    s7().a_change_declares_and_drops_a_quality("Comm.S7Quality");
    enip().a_change_declares_and_drops_a_quality("Comm.PointQuality");
    ads().a_change_declares_and_drops_a_quality("ADS_QUALITY");
}

/// Each change of `trace`, in order.
fn changes(trace: &Trace) -> Vec<Change> {
    trace
        .cycles
        .iter()
        .flat_map(|cycle| cycle.changes.iter().cloned())
        .collect()
}

/// A link's write of `value`, the bytes the variable holds, into the global `path` of the type
/// `type_name`.
fn written(path: &str, type_name: &str, value: &[u8]) -> Change {
    Change {
        source: ChangeSource::Link,
        kind: ChangeKind::VariableWrite {
            path: path.into(),
            type_name: type_name.into(),
            value: value.to_vec(),
        },
    }
}

/// Whether a replay of `trace` in the program of `globals`, which has no link, gives the outputs of
/// the trace.
fn replays(globals: &str, trace: &Trace) {
    let report = TestHarness::from_source(&program(globals, &times(2)))
        .expect("the program builds")
        .runtime_mut()
        .replay_trace(&encode(trace))
        .expect("a replay");
    assert!(report.matched(), "{report:?}");
}

/// Specification 48 RU-59: a trace keeps what the points of an ADS connection write into the program,
/// each once, when the value changes. The device's speed 10 gives `speed` the bytes 10, 0, 0, 0 and
/// `speed_quality` `Good` = 1; the point that is only written, `setpoint`, gives its quality alone:
/// `Good`, and `Stale` = 0 in the scans that begin while a new setpoint is on its way to the device
/// (specification 11, "ADS client configuration and activation"), which a fast computer has none of.
/// A replay without the device shows 10 from the same cycle on. Catches checklist G886: no trace of
/// the points, so that the replay shows 0, and the quality of the written point missing, which the
/// runtime wrote after the scan where no recording takes it; and that quality turned to `Error` because
/// the device gives no value for a point that is only written.
#[test]
fn a_trace_holds_what_the_ads_points_write() {
    let globals = &format!("{GLOBALS} speed_quality, setpoint_quality : ADS_QUALITY;");
    let mut rig = ads();
    rig.change(globals, &times(2)).expect("the change fits");
    let trace = rig.recorded();
    let changes = changes(&trace);
    let of = |global: &str| -> Vec<Change> {
        let of_the_global = |change: &&Change| matches!(&change.kind, ChangeKind::VariableWrite { path, .. } if path == global);
        changes.iter().filter(of_the_global).cloned().collect()
    };
    assert_eq!(of("speed"), [written("speed", "DINT", &[10, 0, 0, 0])]);
    let quality = |global: &str, state: u8| written(global, "ADS_QUALITY", &[state, 0]);
    assert_eq!(of("speed_quality"), [quality("speed_quality", 1)]);
    let (on_its_way, good) = (
        quality("setpoint_quality", 0),
        quality("setpoint_quality", 1),
    );
    let of_the_setpoint = of("setpoint_quality");
    assert_eq!(of_the_setpoint.first(), Some(&good));
    assert!(
        of_the_setpoint
            .iter()
            .all(|change| *change == good || *change == on_its_way),
        "{of_the_setpoint:?}"
    );
    assert_eq!(of("setpoint"), [], "the program itself wrote the setpoint");
    replays(globals, &trace);
}

/// Specification 48 RU-59 for the points of an OPC UA client connection: the sample 10 is one change
/// from a link, and a replay without the server shows it from the same cycle on. The point that is
/// read and written gives nothing: the server reports the setpoint that the program wrote, which its
/// global holds. Catches checklist G886, as for ADS.
#[test]
fn a_trace_holds_what_the_opc_ua_points_write() {
    let mut rig = opcua();
    let trace = rig.recorded();
    assert_eq!(changes(&trace), [written("speed", "DINT", &[10, 0, 0, 0])]);
    replays(GLOBALS, &trace);
}

/// Specification 48 RU-59 with specification 44 §13.3: a tool's write at the address of a variable that a link
/// fills is the variable's value until the link writes it again, which it does before the program runs. Worked
/// by hand: the device's speed is 10 and `speed` lies at `%MD0`; a tool writes 99 there before the 6th recorded
/// scan. The program shows 10 in every scan, and the trace holds in that one the tool's 99, 0, 0, 0 and then the
/// link's 10, 0, 0, 0, with which a replay without the device shows 10 there too. Catches checklist G910: the
/// link's write left out of the trace, as the variable did not show the tool's value yet.
#[test]
fn a_trace_holds_a_links_write_over_a_tools_at_the_variables_address() {
    let globals = "speed AT %MD0 : DINT; setpoint : DINT;";
    let mut rig = s7();
    rig.change(globals, &times(2)).expect("the change fits");
    rig.exchanges(10, 20);
    let debug = DebugControl::new();
    let runtime = rig.harness.runtime_mut();
    runtime.set_debug_control(debug.clone());
    let traces = record_cycles(runtime, 10);
    for scan in 0..10 {
        if scan == 5 {
            let address = IoAddress::parse("%MD0").expect("the address");
            debug
                .try_enqueue_io_write(address, Value::DWord(99))
                .expect("the write is queued");
        }
        rig.scan();
        assert_eq!(
            rig.harness.get_output("P1.shown"),
            Some(Value::DInt(10)),
            "scan {scan}"
        );
    }
    let trace = ended_trace(&traces);
    let of_the_tool = Change {
        source: ChangeSource::ControlLink,
        kind: ChangeKind::AddressWrite {
            area: IoArea::Memory,
            bit: None,
            offset: 0,
            further: vec![],
            bytes: vec![99, 0, 0, 0],
        },
    };
    let expected = [of_the_tool, written("speed", "DINT", &[10, 0, 0, 0])];
    assert_eq!(trace.cycles[5].changes, expected);
    assert_eq!(changes(&trace), expected, "in the other scans none");
    replays(globals, &trace);
}
