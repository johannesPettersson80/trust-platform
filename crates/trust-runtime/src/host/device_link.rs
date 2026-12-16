//! A device's control link from the engineering computer (specification 34 PORT-05): one request
//! at a time over the device's serial port, or over TCP to a bridge to that port on another
//! computer. On it the conformance suite and the test runner run stepped scans (`cycle.step`,
//! specification 11 §6.8.1; specification 44 §14.2): they stop the device, install a program and
//! start the idle program whose record turns the debug surface on.

use std::fmt;
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::{json, Value};
use trust_runtime_client::VersionAdvice;

/// The values a stepped scan carries (specification 11 §6.8.1): written as typed value texts in
/// `inputs` and `direct_inputs`, and read back from `values` and `direct` in the encoding of the
/// conformance artifacts.
pub use trust_runtime_services::cycle_step::{
    decode_value, encode_value, parse_typed_value, typed_value_text,
};

use crate::native::Target;

/// How long a reply to a request other than `program.install` may take: a chip's watchdog interval
/// of four seconds bounds the pass that reads the request, and the record's watchdog of one second
/// bounds a stepped scan (specification 11 §6.8.1, "Scriptable control client").
pub const REPLY_WAIT: Duration = Duration::from_secs(5);

/// How long a device may take to report the state a request moved it to.
const STATE_WAIT: Duration = Duration::from_secs(10);

/// The bytes of one `transfer.part` (specification 34, PORT-05).
const PART_BYTES: usize = 4096;

/// The longest line a device may send; its frames are far shorter.
const LINE_LIMIT: usize = 1 << 20;

/// How long one read of a serial port waits for bytes.
const READ_WAIT: Duration = Duration::from_millis(20);

/// The pause before a bridge is looked at again when the bytes that a read or a write waits for did
/// not move: a reply is read at most this long after it arrived.
const LOOK: Duration = Duration::from_millis(1);

/// The configuration a program for stepped scans is installed with: the debug surface on, which
/// `cycle.step` needs, a watchdog of one second, which bounds every stepped scan, an event store of
/// [`STEPPING_EVENTS`] events, and otherwise the sections a project's `runtime.toml` must have, at
/// their defaults.
const STEPPING_RUNTIME: &str = "\
[bundle]
version = 1

[resource]
name = \"Stepping\"
cycle_interval_ms = 10

[runtime.control]
endpoint = \"unix:///tmp/trust-stepping.sock\"
mode = \"production\"
debug_enabled = true

[runtime.log]
level = \"info\"

[runtime.retain]
mode = \"none\"
save_interval_ms = 1000

[runtime.watchdog]
enabled = true
timeout_ms = 1000
action = \"halt\"

[runtime.fault]
policy = \"halt\"

[runtime.events]
capacity = 16
";

/// The events a program for stepped scans keeps, which also sizes the debugger's buffer of stops a
/// chip keeps beside the program (specification 11 §6.13.3; specification 34 MEM-12): 16 stops take
/// about 1.4 KB, where the ESP32-C6's default of 200 took 17,860 bytes and left a debug-enabled
/// program on a C6 with Wi-Fi on about 4.7 KB. Stepped scans read no event and set no breakpoint.
pub const STEPPING_EVENTS: u32 = 16;

/// The program a run of stepped scans starts first, to load a record whose debug surface is on: it
/// runs no statement, so it cannot fault.
const IDLE_PROGRAM: &str = "PROGRAM SteppingIdle\nEND_PROGRAM\n";

/// Why a request over the link, or the preparation of a program for it, failed.
#[derive(Debug)]
pub enum DeviceLinkError {
    /// The port or the bridge could not be opened.
    Open(String),
    /// The link failed to send or to receive.
    Io(String),
    /// The device refused the request with this error.
    Refused {
        /// The request's type.
        kind: String,
        /// The device's error text.
        error: String,
    },
    /// No reply came within the wait.
    Timeout {
        /// The request's type.
        kind: String,
        /// How long the request waited.
        wait: Duration,
    },
    /// The link closed while a request waited for its reply.
    Closed {
        /// The request's type.
        kind: String,
    },
    /// The device sent a line longer than any reply.
    LineTooLong,
    /// The device answered, but not as the request needs.
    Device(String),
    /// A program for the device could not be built.
    Build(String),
}

impl fmt::Display for DeviceLinkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(reason) | Self::Io(reason) | Self::Device(reason) | Self::Build(reason) => {
                formatter.write_str(reason)
            }
            Self::Refused { kind, error } => write!(formatter, "{kind} refused: {error}"),
            Self::Timeout { kind, wait } => {
                write!(
                    formatter,
                    "no reply to {kind} within {} s",
                    wait.as_secs_f64()
                )
            }
            Self::Closed { kind } => {
                write!(
                    formatter,
                    "the device link closed while {kind} waited for its reply"
                )
            }
            Self::LineTooLong => {
                write!(
                    formatter,
                    "the device sent a line longer than {LINE_LIMIT} bytes"
                )
            }
        }
    }
}

impl std::error::Error for DeviceLinkError {}

/// The byte stream to a device.
trait Stream: Read + Write {}

impl<T: Read + Write> Stream for T {}

/// A TCP bridge to a device's serial port, read and written without blocking: no read or write on
/// it waits with a time limit, since on Windows a connection whose blocking receive or send ran out
/// of time is in an indeterminate state and should be closed (Microsoft, `SO_RCVTIMEO` and
/// `SO_SNDTIMEO`), while the link keeps the bridge for every request (specification 11 §6.5,
/// "Connections that wait for bytes"; checklist G507). A read that finds nothing pauses for
/// [`LOOK`] and says so, as a serial port's read that waited; a write looks again every [`LOOK`]
/// while the bridge takes no byte, as a blocking write waits.
struct Bridge(TcpStream);

impl Bridge {
    fn open(address: &str) -> std::io::Result<Self> {
        let stream = TcpStream::connect(address)?;
        stream.set_nodelay(true)?;
        stream.set_nonblocking(true)?;
        Ok(Self(stream))
    }
}

impl Read for Bridge {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let read = self.0.read(buffer);
        if read
            .as_ref()
            .is_err_and(|error| error.kind() == ErrorKind::WouldBlock)
        {
            thread::sleep(LOOK);
        }
        read
    }
}

impl Write for Bridge {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        loop {
            match self.0.write(bytes) {
                Err(error) if error.kind() == ErrorKind::WouldBlock => thread::sleep(LOOK),
                written => return written,
            }
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

/// A device's control link: newline-delimited JSON, one request at a time, with the device's own
/// log lines between the replies passed over (specification 34, PORT-05).
pub struct DeviceLink {
    port: Box<dyn Stream>,
    buffer: Vec<u8>,
    next_id: u64,
    /// The update the device and these tools need, read when the link opened.
    version_advice: Option<VersionAdvice>,
    /// The device's control token, which every request carries (specification 34 PORT-06).
    token: Option<String>,
}

impl DeviceLink {
    /// Opens `port`: a serial port, opened without resetting the device (the data terminal ready
    /// line on and the request to send line off, as the USB serial link of an ESP32 reads a reset
    /// from the other combinations), or `tcp://<host>:<port>`, a bridge to the device's serial port
    /// on another computer. Every request carries `token`, the device's control token, when there is
    /// one: a device whose settings set a token refuses a request without it (specification 34
    /// PORT-06; specification 11 §6.8.1). The device then takes this computer's clock
    /// (`give_clock`), and its truST version is read (`version_advice`).
    ///
    /// # Errors
    ///
    /// [`DeviceLinkError::Open`] when the port or the bridge cannot be opened.
    pub fn open(port: &str, token: Option<&str>) -> Result<Self, DeviceLinkError> {
        let open = |reason: String| DeviceLinkError::Open(format!("open '{port}': {reason}"));
        let stream: Box<dyn Stream> = if let Some(address) = port.strip_prefix("tcp://") {
            Box::new(Bridge::open(address).map_err(|error| open(error.to_string()))?)
        } else {
            let mut serial = serialport::new(port, 115_200)
                .timeout(READ_WAIT)
                .dtr_on_open(true)
                .open()
                .map_err(|error| open(error.to_string()))?;
            serial
                .write_request_to_send(false)
                .map_err(|error| open(error.to_string()))?;
            Box::new(serial)
        };
        let mut link = Self {
            port: stream,
            buffer: Vec::new(),
            next_id: 1,
            version_advice: None,
            token: token.map(str::to_string),
        };
        link.give_clock();
        link.version_advice = link.read_version_advice();
        Ok(link)
    }

    /// The update the device and these tools need when the device's truST version is not theirs
    /// (specification 34 TARGET-05), which a tool says before it goes on; none when they are the
    /// same release or the device did not report a version.
    #[must_use]
    pub fn version_advice(&self) -> Option<&VersionAdvice> {
        self.version_advice.as_ref()
    }

    /// Reads the device's version from `status`; a device that does not answer is left to the
    /// requests that follow.
    fn read_version_advice(&mut self) -> Option<VersionAdvice> {
        let status = self.call("status", None, REPLY_WAIT).ok()?;
        let version = status.get("version")?.as_str()?;
        VersionAdvice::for_versions(env!("CARGO_PKG_VERSION"), version)
    }

    /// Gives the device this computer's clock with `clock.set` (specification 11, the runtime clock
    /// contract; specification 34 TARGET-06): a device without a battery-held clock takes its time
    /// from the computer that talks to it. A refusal, or the `unsupported request` of a firmware
    /// without a clock, changes nothing.
    fn give_clock(&mut self) {
        let Ok(since) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) else {
            return;
        };
        let utc_ms = u64::try_from(since.as_millis()).unwrap_or(u64::MAX);
        let _ = self.call("clock.set", Some(json!({ "utc_ms": utc_ms })), REPLY_WAIT);
    }

    /// Sends request `kind` with `params` and returns the result of its reply, which must come
    /// within `wait`.
    ///
    /// # Errors
    ///
    /// The [`DeviceLinkError`] of a link that failed, of a reply that did not come, or the device's
    /// refusal.
    pub fn call(
        &mut self,
        kind: &str,
        params: Option<Value>,
        wait: Duration,
    ) -> Result<Value, DeviceLinkError> {
        let id = self.next_id;
        self.next_id += 1;
        let mut request = json!({"id": id, "type": kind});
        if let Some(token) = &self.token {
            request["auth"] = Value::from(token.as_str());
        }
        if let Some(params) = params {
            request["params"] = params;
        }
        let mut line = request.to_string().into_bytes();
        line.push(b'\n');
        self.port
            .write_all(&line)
            .and_then(|()| self.port.flush())
            .map_err(|error| DeviceLinkError::Io(format!("send {kind}: {error}")))?;
        let deadline = Instant::now() + wait;
        let mut chunk = [0u8; 4096];
        loop {
            while let Some(end) = self.buffer.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = self.buffer.drain(..=end).collect();
                let text = String::from_utf8_lossy(&line);
                let Some(start) = text.find("{\"id\"") else {
                    continue;
                };
                let Ok(reply) = serde_json::from_str::<Value>(text[start..].trim_end()) else {
                    continue;
                };
                if reply.get("id").and_then(Value::as_u64) != Some(id) {
                    continue;
                }
                if reply.get("ok").and_then(Value::as_bool) == Some(true) {
                    return Ok(reply.get("result").cloned().unwrap_or_default());
                }
                return Err(DeviceLinkError::Refused {
                    kind: kind.to_string(),
                    error: reply
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("no error text")
                        .to_string(),
                });
            }
            if Instant::now() >= deadline {
                return Err(DeviceLinkError::Timeout {
                    kind: kind.to_string(),
                    wait,
                });
            }
            match self.port.read(&mut chunk) {
                Ok(0) => {
                    return Err(DeviceLinkError::Closed {
                        kind: kind.to_string(),
                    });
                }
                Ok(read) => self.buffer.extend_from_slice(&chunk[..read]),
                // A read that waited for nothing: a serial port's timeout, a socket's would-block.
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                    ) => {}
                Err(error) => {
                    return Err(DeviceLinkError::Io(format!(
                        "read the reply to {kind}: {error}"
                    )));
                }
            }
            if self.buffer.len() > LINE_LIMIT {
                return Err(DeviceLinkError::LineTooLong);
            }
        }
    }

    /// The resource state the device reports.
    ///
    /// # Errors
    ///
    /// The [`DeviceLinkError`] of the `status` request.
    pub fn state(&mut self) -> Result<String, DeviceLinkError> {
        let status = self.call("status", None, REPLY_WAIT)?;
        status
            .get("state")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| DeviceLinkError::Device("status named no state".to_string()))
    }

    /// Waits until the device reports `wanted`.
    ///
    /// # Errors
    ///
    /// [`DeviceLinkError::Device`] when another state lasts longer than ten seconds.
    pub fn wait_for(&mut self, wanted: &str) -> Result<(), DeviceLinkError> {
        let deadline = Instant::now() + STATE_WAIT;
        loop {
            let state = self.state()?;
            if state == wanted {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(DeviceLinkError::Device(format!(
                    "the device is {state}, not {wanted}"
                )));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Leaves the device Stopped: `shutdown` stops a running, paused or faulted program
    /// (specification 34 STATE-08), and a faulted one is never started again on the way.
    ///
    /// # Errors
    ///
    /// The [`DeviceLinkError`] of a request, or of a device that does not stop: one whose stop
    /// failed stays faulted with the stop's error.
    pub fn stop(&mut self) -> Result<(), DeviceLinkError> {
        if self.state()? == "stopped" {
            return Ok(());
        }
        self.call("shutdown", None, REPLY_WAIT)?;
        self.wait_for("stopped")
    }

    /// Installs `container` on the device, which it leaves Stopped (specification 34 §11.2): the
    /// transfer in parts, then `program.install`, whose reply comes once the device has committed the
    /// container. The next cold restart of a step loads the program.
    ///
    /// # Errors
    ///
    /// The [`DeviceLinkError`] of a request.
    pub fn install(&mut self, container: &[u8]) -> Result<(), DeviceLinkError> {
        self.stop()?;
        let digest = trust_runtime_core::deployment::sha256(container);
        let begun = self.call(
            "transfer.begin",
            Some(json!({"bytes": container.len(), "sha256": hex(&digest)})),
            REPLY_WAIT,
        )?;
        let transfer = begun
            .get("transfer")
            .cloned()
            .ok_or_else(|| DeviceLinkError::Device("transfer.begin named no transfer".into()))?;
        for (index, part) in container.chunks(PART_BYTES).enumerate() {
            self.call(
                "transfer.part",
                Some(json!({
                    "transfer": transfer,
                    "offset": index * PART_BYTES,
                    "data": base64::engine::general_purpose::STANDARD.encode(part),
                    "crc32": format!("{:08x}", trust_runtime_core::crc32::checksum(part)),
                })),
                REPLY_WAIT,
            )?;
        }
        self.call(
            "program.install",
            Some(json!({"transfer": transfer})),
            install_wait(container.len()),
        )?;
        Ok(())
    }

    /// Prepares the device for stepped scans: a device takes its debug surface from the record of the
    /// program it has loaded (specification 34 §5.1), and `cycle.step` needs it on, so the idle
    /// program, compiled for `target` with `toolchain` in folder `work`, is installed, started and
    /// stopped.
    ///
    /// # Errors
    ///
    /// The [`DeviceLinkError`] of the idle program's build or of a request.
    pub fn prepare_steps(
        &mut self,
        target: Target,
        toolchain: &crate::native::Toolchain,
        work: &Path,
    ) -> Result<(), DeviceLinkError> {
        let mut built = crate::native::build(
            &[crate::harness::SourceFile::new(IDLE_PROGRAM)],
            &crate::native::Options {
                target,
                hooks: false,
            },
            toolchain,
            &work.join("native"),
        )
        .map_err(|error| DeviceLinkError::Build(format!("the idle program: {error}")))?;
        // A device admits what a key it trusts signed: the user's own (specification 44 §5.11).
        crate::native::user_key()
            .and_then(|key| crate::native::sign(&mut built.image, &key))
            .map_err(|error| DeviceLinkError::Build(format!("the idle program: {error}")))?;
        let container = stepping_container(&built.image, work)?;
        self.install(&container)?;
        self.call("restart", Some(json!({"mode": "cold"})), REPLY_WAIT)?;
        self.wait_for("running")?;
        self.stop()
    }
}

/// The container of program image `image` for stepped scans, with the deployment record of a project
/// whose debug surface is on; `work` is a folder the build may write to.
///
/// # Errors
///
/// [`DeviceLinkError::Build`] when the record or the container cannot be written.
pub fn stepping_container(image: &[u8], work: &Path) -> Result<Vec<u8>, DeviceLinkError> {
    let build = |error: String| DeviceLinkError::Build(error);
    std::fs::create_dir_all(work)
        .and_then(|()| std::fs::write(work.join("runtime.toml"), STEPPING_RUNTIME))
        .map_err(|error| build(error.to_string()))?;
    let record =
        crate::deployment::image_record(work, image).map_err(|error| build(error.to_string()))?;
    trust_runtime_services::installation::encode_image(
        trust_runtime_services::installation::FIRST_SEQUENCE,
        image,
        &record,
    )
    .map_err(|error| build(error.to_string()))
}

/// How long the reply to `program.install` of a container of `bytes` may take (specification 11
/// §6.8.1): T = 4 + 0.4 × ⌈L / 4096⌉ + 0.01 × ⌈L / 256⌉ seconds.
#[must_use]
pub fn install_wait(bytes: usize) -> Duration {
    let blocks = u32::try_from(bytes.div_ceil(4096)).unwrap_or(u32::MAX);
    let lines = u32::try_from(bytes.div_ceil(256)).unwrap_or(u32::MAX);
    Duration::from_secs(4) + Duration::from_millis(400) * blocks + Duration::from_millis(10) * lines
}

/// The lowercase hexadecimal text of `bytes`.
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::sync::{Arc, Mutex};

    use super::*;

    /// A device behind a TCP bridge whose settings set the control token `token` (specification 34
    /// PORT-06): it records each request and answers it, `missing auth token` without a token and
    /// `invalid auth token` with another, as a device refuses them.
    fn device_with_token(token: &'static str) -> (String, Arc<Mutex<Vec<Value>>>) {
        let listener =
            std::net::TcpListener::bind("127.0.0.1:0").expect("bind the device's bridge");
        let port = format!(
            "tcp://{}",
            listener.local_addr().expect("the bridge's address")
        );
        let seen = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&seen);
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().expect("the link connects");
            let mut replies = stream.try_clone().expect("the bridge's stream");
            for line in BufReader::new(stream).lines() {
                let Ok(line) = line else { break };
                let request: Value = serde_json::from_str(&line).expect("a JSON request");
                // A device writes `id` first, and the link takes a reply by its leading `{"id"`.
                let id = &request["id"];
                let reply = match request.get("auth").and_then(Value::as_str) {
                    Some(auth) if auth == token => format!(
                        r#"{{"id":{id},"ok":true,"result":{{"version":"{}"}}}}"#,
                        env!("CARGO_PKG_VERSION")
                    ),
                    Some(_) => format!(r#"{{"id":{id},"ok":false,"error":"invalid auth token"}}"#),
                    None => format!(r#"{{"id":{id},"ok":false,"error":"missing auth token"}}"#),
                };
                recorded.lock().expect("the requests").push(request);
                if writeln!(replies, "{reply}").is_err() {
                    break;
                }
            }
        });
        (port, seen)
    }

    /// Specification 34 PORT-06 (G92): once a device's settings set a control token, every request
    /// of its link carries it, the clock and the version that the link takes and reads as it opens
    /// among them; a link without it is refused with the device's reason. Catches the link of
    /// `trust-dev test --device` that sent no token, whose first request, `clock.set`, the toolkit's
    /// chip refused with `missing auth token`.
    #[test]
    fn a_link_with_the_devices_token_sends_it_with_every_request() {
        let (port, seen) = device_with_token("s3cret");
        let mut link = DeviceLink::open(&port, Some("s3cret")).expect("the link opens");
        link.call("status", None, REPLY_WAIT)
            .expect("the device answers");
        let seen = seen.lock().expect("the requests").clone();
        let kinds: Vec<&str> = seen
            .iter()
            .map(|request| request["type"].as_str().unwrap_or_default())
            .collect();
        assert_eq!(kinds, ["clock.set", "status", "status"]);
        assert!(
            seen.iter().all(|request| request["auth"] == "s3cret"),
            "{seen:?}"
        );

        let (port, _) = device_with_token("s3cret");
        let mut link = DeviceLink::open(&port, None).expect("the link opens");
        let refusal = link
            .call("status", None, REPLY_WAIT)
            .expect_err("a request without the token is refused");
        assert_eq!(refusal.to_string(), "status refused: missing auth token");
    }

    /// Specification 11 §6.5, "Connections that wait for bytes" (checklist G507): a bridge has no
    /// receive or send time limit, and a read of it while nothing came returns at once that nothing
    /// came; the device keeps its end open for 2 s, so a blocking read would end only then. Wrong
    /// behaviour caught: the bridge read with a time limit of 20 ms and read again after the limit
    /// ran out, which leaves a Windows connection in an indeterminate state, and a blocking read.
    #[test]
    fn a_bridge_is_read_without_a_time_limit_and_without_waiting() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind the bridge");
        let address = listener.local_addr().expect("the bridge's address");
        std::thread::spawn(move || {
            let (end, _) = listener.accept().expect("the link connects");
            std::thread::sleep(Duration::from_secs(2));
            drop(end);
        });
        let mut bridge = Bridge::open(&address.to_string()).expect("the bridge opens");
        assert_eq!(bridge.0.read_timeout().expect("read time limit"), None);
        assert_eq!(bridge.0.write_timeout().expect("write time limit"), None);

        let started = Instant::now();
        let mut incoming = [0_u8; 16];
        let read = bridge.read(&mut incoming);
        assert_eq!(
            read.as_ref().map_err(std::io::Error::kind).err(),
            Some(ErrorKind::WouldBlock),
            "{read:?}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "{:?}",
            started.elapsed()
        );
    }

    /// A device behind a bridge that answers `status` 150 ms after the request, 150 looks of the
    /// link, is answered on the same link: the link keeps looking until the reply comes, within
    /// the request's wait. Wrong behaviour caught: a call that gave up, or failed, the first time
    /// that the bridge had nothing.
    #[test]
    fn a_reply_that_comes_after_many_looks_answers_its_request() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind the bridge");
        let port = format!(
            "tcp://{}",
            listener.local_addr().expect("the bridge's address")
        );
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().expect("the link connects");
            let mut replies = stream.try_clone().expect("the bridge's stream");
            for line in BufReader::new(stream).lines() {
                let Ok(line) = line else { break };
                let request: Value = serde_json::from_str(&line).expect("a JSON request");
                let id = &request["id"];
                if request["type"] == "status" && id.as_u64() > Some(2) {
                    std::thread::sleep(Duration::from_millis(150));
                }
                let reply = format!(r#"{{"id":{id},"ok":true,"result":{{"state":"running"}}}}"#);
                if writeln!(replies, "{reply}").is_err() {
                    break;
                }
            }
        });
        let mut link = DeviceLink::open(&port, None).expect("the link opens");
        let started = Instant::now();
        let status = link
            .call("status", None, REPLY_WAIT)
            .expect("the late reply answers the request");
        assert_eq!(status, json!({"state": "running"}));
        assert!(
            started.elapsed() >= Duration::from_millis(150),
            "{:?}",
            started.elapsed()
        );
    }

    /// Specification 11 §6.8.1: the wait for the reply to an install of L bytes is
    /// 4 + 0.4 × ⌈L/4096⌉ + 0.01 × ⌈L/256⌉ seconds. For the C6's 83,499-byte pasteurizer that is
    /// 4 + 0.4 × 21 + 0.01 × 327 = 15.67 s. Catches a wait that rounds the blocks down, which a
    /// container just over a block's size would time out by.
    #[test]
    fn the_install_wait_follows_the_specifications_formula() {
        assert_eq!(install_wait(83_499), Duration::from_millis(15_670));
        assert_eq!(
            install_wait(4_097),
            Duration::from_millis(4_000 + 800 + 170)
        );
    }
}

#[cfg(test)]
#[path = "device_link_tests.rs"]
mod stepping_tests;
