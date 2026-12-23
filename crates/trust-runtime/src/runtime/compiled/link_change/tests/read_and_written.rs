//! The points that the device and a running program share (specification 11, "Points that are read and
//! written"): one scenario over an ADS, an EtherNet/IP and an OPC UA client connection, each against
//! the stand-in for its device. The order in which a value, a write and a report cross each other has
//! its tests beside each client.

use super::*;
use crate::debug::DebugControl;

/// A program whose DINT `command` is the `read_write` point of a link, and starts at 5. The device holds
/// 40 before the link starts.
struct Shared {
    link: &'static str,
    harness: TestHarness,
    libraries: &'static [&'static str],
    /// The tools and the HMI, which write a global between two scans.
    tools: DebugControl,
    /// The device's own program sets its value.
    set: Box<dyn Fn(i32)>,
    /// What the device holds.
    held: Box<dyn Fn() -> i32>,
    /// How many values the device was given.
    writes: Box<dyn Fn() -> usize>,
}

/// The program with the globals `more`: it gives the device the value of `order` once, and sets
/// `command` with `first` in its first scan.
fn shared_program(more: &str, first: &str) -> String {
    let globals = format!("command : DINT := 5; order : DINT; started : BOOL; {more}");
    let body = format!(
        "IF NOT started THEN {first}; started := TRUE; END_IF;\n\
         IF order <> 0 THEN command := order; order := 0; END_IF;"
    );
    program(&globals, &body)
}

/// The device's side of a link: what [`Shared`] keeps of it, and how the link starts.
struct Device {
    link: &'static str,
    libraries: &'static [&'static str],
    connect: Box<dyn FnOnce(&mut TestHarness)>,
    set: Box<dyn Fn(i32)>,
    held: Box<dyn Fn() -> i32>,
    writes: Box<dyn Fn() -> usize>,
}

fn ads_device() -> Device {
    let device = AdsDevice::new(vec![dint_symbol("MAIN.Command", 0)]);
    let (setting, holding) = (Arc::clone(&device.values), Arc::clone(&device.values));
    let writes = Arc::clone(&device.writes);
    let config = parse_ads_toml(
        "[[connections]]\nname = \"line1\"\ntarget_net_id = \"5.23.91.12.1.1\"\n\
         host = \"192.168.10.5\"\nams_port = 851\ntransport = \"plain\"\n\
         insecure_transport = true\n\
         [[connections.points]]\nsymbol = \"MAIN.Command\"\nvar = \"command\"\ntype = \"DINT\"\n\
         access = \"read_write\"\n",
    )
    .expect("an ads.toml");
    Device {
        link: "ADS",
        libraries: &[],
        connect: Box::new(move |harness| {
            let runtime = harness.runtime_mut();
            runtime
                .start_ads_connection(&config.connections[0], device, Duration::from_millis(1))
                .expect("the point binds the global");
        }),
        set: Box::new(move |value| {
            let mut values = setting.lock().expect("the values");
            values.insert("command".into(), Value::DInt(value));
        }),
        held: Box::new(move || dint(&holding, "command").expect("the device's value")),
        writes: Box::new(move || writes.load(Ordering::SeqCst)),
    }
}

fn enip_device() -> Device {
    let controller = Arc::new(Controller::start(0));
    controller.add(
        "Command",
        DataType::Atomic(code::DINT),
        4,
        vec![0; 4],
        true,
    );
    let port = controller.port();
    let (setting, holding) = (Arc::clone(&controller), Arc::clone(&controller));
    let config = parse_enip_toml(&format!(
        "[[connections]]\nname = \"line1\"\nhost = \"127.0.0.1\"\nport = {port}\n\
         cycle_ms = 10\nretry_ms = 100\n\
         [[connections.points]]\nvar = \"command\"\ntag = \"Command\"\naccess = \"read_write\"\n"
    ))
    .expect("an enip.toml");
    Device {
        link: "EtherNet/IP",
        libraries: &[ALARM, COMM],
        connect: Box::new(move |harness| {
            let runtime = harness.runtime_mut();
            runtime
                .start_enip_connection(&config.connections[0])
                .expect("the point binds the global");
        }),
        set: Box::new(move |value| setting.set_bytes("Command", value.to_le_bytes().to_vec())),
        held: Box::new(move || {
            let bytes = holding.bytes("Command").expect("the tag");
            i32::from_le_bytes(bytes.try_into().expect("4 bytes"))
        }),
        writes: Box::new(move || controller.count("write_tag Command")),
    }
}

fn opcua_device() -> Device {
    let server = Arc::new(OpcUaNodes::default());
    let (setting, holding, counting) = (
        Arc::clone(&server),
        Arc::clone(&server),
        Arc::clone(&server),
    );
    Device {
        link: "OPC UA",
        libraries: &[],
        connect: Box::new(move |harness| {
            connect_opcua(harness, &server, &[("command", 2, "dint", "read_write")]);
        }),
        set: Box::new(move |value| {
            let mut held = setting.held.lock().expect("the nodes");
            held.insert("command".into(), OpcUaVariant::Int32(value));
            let mut samples = setting.samples.lock().expect("the values");
            samples.insert("command".into(), Value::DInt(value));
        }),
        held: Box::new(move || match holding.held.lock().expect("the nodes")["command"] {
            OpcUaVariant::Int32(value) => value,
            ref other => panic!("no DINT: {other:?}"),
        }),
        writes: Box::new(move || counting.writes.load(Ordering::SeqCst)),
    }
}

impl Shared {
    /// The program, which sets `command` with `first` in its first scan, linked to `device`.
    fn start(device: Device, first: &str) -> Self {
        (device.set)(40);
        let source = shared_program("", first);
        let mut harness = TestHarness::from_sources(&with(device.libraries, &source))
            .expect("the program builds");
        let tools = DebugControl::new();
        harness.runtime_mut().set_debug_control(tools.clone());
        (device.connect)(&mut harness);
        Self {
            link: device.link,
            harness,
            libraries: device.libraries,
            tools,
            set: device.set,
            held: device.held,
            writes: device.writes,
        }
    }

    fn command(&self) -> i32 {
        match self.harness.runtime().read_global("command") {
            Some(Value::DInt(value)) => value,
            other => panic!("no DINT: {other:?}"),
        }
    }

    /// One scan, 10 ms after the last, which must not fault.
    fn scan(&mut self) {
        self.harness.advance_time(PlcTime::from_millis(10));
        assert_eq!(self.harness.cycle().errors, [], "{}", self.link);
        thread::sleep(Duration::from_millis(5));
    }

    /// Scans until `done`.
    fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + WAIT;
        while !done(self) {
            let late = format!("{}: no {what} within {WAIT:?}", self.link);
            assert!(Instant::now() < deadline, "{late}");
            self.scan();
        }
    }

    /// Something of the runtime's side writes `value` into `global`, as the next scan starts. That scan
    /// leaves `then` in `command`, and so does each one until the device holds it, and for 40 scans more,
    /// in which the device was given one value.
    fn write(&mut self, global: &str, value: i32, then: i32) {
        let writes = (self.writes)();
        self.tools
            .try_enqueue_global_write(global, Value::DInt(value))
            .expect("the write is queued");
        self.scan();
        let link = self.link;
        assert_eq!(self.command(), then, "{link}: the scan of the change");
        self.until("written value at the device", |rig| {
            assert_eq!(rig.command(), then, "{link}: before the device took it");
            (rig.held)() == then
        });
        for _ in 0..40 {
            self.scan();
            assert_eq!(self.command(), then, "{link}: after the device took it");
        }
        assert_eq!((self.writes)(), writes + 1, "{link}: one write of a change");
    }

    /// The device keeps `value` through 40 scans and was given nothing, and the program has it.
    fn stays(&mut self, value: i32, writes: usize, when: &str) {
        for _ in 0..40 {
            self.scan();
        }
        let seen = (self.command(), (self.held)(), (self.writes)());
        assert_eq!(seen, (value, value, writes), "{}: {when}", self.link);
    }
}

/// The device holds 40 as the program starts, whose global starts at 5. The program takes the 40 and
/// writes nothing. The program's own 41 goes out once, and so does the 42 of a tool; until the device
/// has each, and after, no scan shows an older value. The device's own 43 comes in. A cold and a warm
/// restart and an online change write nothing, and the program has the 43 again. Catches checklist G917
/// (the 5 at the device after a start or a restart), G926 (40 back in the global after the program set
/// 41, and 41 written in many scans) and G929 (the tool's 42 lost, on each of the links).
#[test]
fn a_device_and_a_program_share_the_value_of_a_point() {
    for device in [ads_device(), enip_device(), opcua_device()] {
        let mut rig = Shared::start(device, "");
        rig.until("value of the device", |rig| rig.command() == 40);
        rig.stays(40, 0, "after the start");
        rig.write("order", 41, 41);
        rig.write("command", 42, 42);
        (rig.set)(43);
        rig.until("new value of the device", |rig| rig.command() == 43);
        rig.stays(43, 2, "after the device's own change");
        for mode in [RestartMode::Cold, RestartMode::Warm] {
            let restarted = rig.harness.runtime_mut().restart(mode);
            restarted.expect("the program starts again");
            assert_eq!(rig.command(), 5, "{}: the start's value", rig.link);
            rig.until("value after a restart", |rig| rig.command() == 43);
            rig.stays(43, 2, "after a restart");
        }
        let changed = shared_program("more : DINT;", "");
        rig.harness
            .reload_sources(&with(rig.libraries, &changed))
            .expect("the change fits the point");
        assert_eq!(rig.command(), 43, "{}: after the change", rig.link);
        rig.stays(43, 2, "after an online change");
    }
}

/// The program sets the global to 7 in its first scan, before the device gave a value. The device's 40
/// never shows, and the device gets the 7, once. Catches a first assignment that is taken for the value of
/// the start.
#[test]
fn what_a_program_sets_in_its_first_scan_goes_to_the_device() {
    for device in [ads_device(), enip_device(), opcua_device()] {
        let mut rig = Shared::start(device, "command := 7");
        rig.scan();
        assert_eq!(rig.command(), 7, "{}: the first scan", rig.link);
        rig.until("first value at the device", |rig| {
            assert_eq!(rig.command(), 7, "{}: before the device took it", rig.link);
            (rig.held)() == 7
        });
        rig.stays(7, 1, "after the first scan");
    }
}
