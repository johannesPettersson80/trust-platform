//! The requests of the program's blocks against a CPU stand-in on 127.0.0.1 (specification 51 §6,
//! §7 and §10 item 6): a get and a put, their ranges split by the PDU size, the refusals of the
//! CPU, a connection that is not open and a request that goes unanswered. Each test names the wrong
//! behaviour it would catch.

use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};

use super::super::config::{parse_s7_toml, S7Connection};
use super::super::fake::{Behaviour, FakeCpu, Seen, DATA_BLOCK, FLAGS};
use super::super::worker::{spawn, AllowList};
use super::*;

/// How long a test waits for the stand-in and the worker.
const WAIT: Duration = Duration::from_secs(20);

/// The connection `press1` to `127.0.0.1:port`, whose one point writes, so that the worker asks
/// nothing of the CPU by itself.
fn connection(port: u16, retry_ms: u64, timeout_ms: u64) -> Arc<S7Connection> {
    let text = format!(
        "[[connections]]\nname = \"press1\"\nhost = \"127.0.0.1\"\nport = {port}\nslot = 1\n\
         cycle_ms = 20\ntimeout_ms = {timeout_ms}\nretry_ms = {retry_ms}\n\n\
         [[connections.points]]\nvar = \"setpoint\"\naddress = \"DB10.DBD0\"\ntype = \"REAL\"\n\
         access = \"write\"\n"
    );
    Arc::new(
        parse_s7_toml(&text)
            .expect("the file is valid")
            .connections
            .remove(0),
    )
}

/// A connection's worker, whose requests a test queues and whose outcomes it takes.
struct Rig {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

impl Rig {
    /// Starts the worker of the connection to `port`, which the list allows, with an attempt and a
    /// request of `timeout_ms` each.
    fn start(port: u16, retry_ms: u64, timeout_ms: u64) -> Self {
        let connection = connection(port, retry_ms, timeout_ms);
        let shared = Arc::new(Shared::new(&connection));
        let allow = Arc::new(AllowList::default());
        let entry = format!("127.0.0.1:{port}")
            .parse::<ConnectEntry>()
            .expect("an entry");
        allow.set(SocketAllowList::new(vec![entry], Vec::new()));
        let worker = spawn(connection, Arc::clone(&shared), allow).expect("a thread starts");
        Self {
            shared,
            worker: Some(worker),
        }
    }

    /// Starts the worker and waits until its connection is open.
    fn open(cpu: &FakeCpu) -> Self {
        let rig = Self::start(cpu.port(), 100, 500);
        rig.wait_until("the connection to open", |state| state.opened.is_some());
        rig
    }

    /// Waits until `done` holds of the shared state.
    fn wait_until(&self, what: &str, done: impl Fn(&State) -> bool) {
        let started = Instant::now();
        while !done(&self.shared.lock()) {
            assert!(started.elapsed() < WAIT, "no {what} within {WAIT:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Queues a request of the block `Main.Block` for `address` and gives its number.
    fn ask(&self, address: &str, order: Order) -> u64 {
        let address: Address = address.parse().expect("an address");
        let id = self.shared.lock().blocks.add("Main.Block", address, order);
        self.shared.notify();
        id
    }

    /// Waits for the outcome of request `id`.
    fn outcome(&self, id: u64) -> Outcome {
        let started = Instant::now();
        loop {
            if let Some(outcome) = self.shared.lock().blocks.outcome(id) {
                return outcome;
            }
            assert!(started.elapsed() < WAIT, "no outcome within {WAIT:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// What the link recorded so far.
    fn records(&self) -> Vec<trust_runtime_services::events::S7Record> {
        let now = self.shared.now_ms();
        self.shared.lock().take_records(now)
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.shared.close();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// The reads and writes the stand-in saw, in order.
fn requests_of(cpu: &FakeCpu) -> Vec<Seen> {
    cpu.seen()
        .into_iter()
        .filter(|seen| matches!(seen, Seen::Read(_) | Seen::Write(_)))
        .collect()
}

/// The bytes 0, 1, 2, ... up to `count`, cut to a byte, times `step`.
fn counting(count: usize, step: usize) -> Vec<u8> {
    (0..count)
        .map(|index| u8::try_from(index * step % 256).expect("a byte"))
        .collect()
}

/// Specification 51 §6 items 4 and 6, worked by hand. DB10 holds 0, 1, 2, ... 63. A get of 4 bytes
/// from `DB10.DBB4` is one item of byte 4, bit address 4 × 8 = 32, and gives 4, 5, 6, 7. A put of
/// AA BB CC at `DB10.DBW8`, which names its first byte whatever its width letter, is one item of
/// byte 8, bit address 64, and the stand-in's bytes 8 to 10 become AA BB CC. In the flags, byte
/// 10 holds 0000 1000: a get of one byte at `M10.3` is the one bit, bit address 10 × 8 + 3 = 83,
/// and gives 1; a put of 1 at `M10.4`, bit address 84, makes the byte 0001 1000, 0x18. Catches a
/// range that goes to the wrong byte, a width letter that changes how many bytes move, a bit that
/// moves as a whole byte, and a put that is not written to the CPU.
#[test]
fn a_get_and_a_put_move_their_bytes_and_a_bit_moves_as_one_byte() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(DATA_BLOCK, 10, &counting(64, 1));
    let mut flags = vec![0; 16];
    flags[10] = 0b0000_1000;
    cpu.set(FLAGS, 0, &flags);
    let rig = Rig::open(&cpu);

    let get = rig.ask("DB10.DBB4", Order::Get(4));
    assert_eq!(rig.outcome(get), Ok(vec![4, 5, 6, 7]));
    let put = rig.ask("DB10.DBW8", Order::Put(vec![0xAA, 0xBB, 0xCC]));
    assert_eq!(rig.outcome(put), Ok(Vec::new()));
    assert_eq!(cpu.get(DATA_BLOCK, 10)[8..11], [0xAA, 0xBB, 0xCC]);
    let bit = rig.ask("M10.3", Order::Get(1));
    assert_eq!(rig.outcome(bit), Ok(vec![1]));
    let set = rig.ask("M10.4", Order::Put(vec![1]));
    assert_eq!(rig.outcome(set), Ok(Vec::new()));
    assert_eq!(cpu.get(FLAGS, 0)[10], 0x18);

    assert_eq!(
        requests_of(&cpu),
        [
            Seen::Read(vec![(DATA_BLOCK, 10, 32, 4)]),
            Seen::Write(vec![((DATA_BLOCK, 10, 64, 3), vec![0xAA, 0xBB, 0xCC])]),
            Seen::Read(vec![(FLAGS, 0, 83, 1)]),
            Seen::Write(vec![((FLAGS, 0, 84, 1), vec![1])]),
        ]
    );
    assert!(rig
        .records()
        .iter()
        .all(|record| record.event != "request_failed"));
}

/// Specification 51 §10 item 6, worked by hand for a CPU that takes a PDU of 240 bytes: one item
/// of a read carries at most 240 − 18 = 222 bytes and one of a write 240 − 28 = 212. A get of 500
/// bytes from byte 0 goes in three requests of 222, 222 and 56 bytes, at bit addresses 0, 222 × 8 =
/// 1776 and 444 × 8 = 3552, and gives the 500 bytes whole. A put of 500 bytes goes in 212, 212 and
/// 76 bytes, at bit addresses 0, 1696 and 3392, and the stand-in holds the 500 bytes. Catches a
/// range sent as one item that the CPU would refuse, parts that overlap or leave a gap, and a
/// last part of the wrong length.
#[test]
fn a_range_longer_than_the_pdu_goes_in_parts() {
    let cpu = FakeCpu::start(Behaviour {
        pdu: 240,
        ..Behaviour::default()
    });
    cpu.set(DATA_BLOCK, 10, &counting(600, 1));
    let rig = Rig::open(&cpu);

    let get = rig.ask("DB10.DBB0", Order::Get(500));
    assert_eq!(rig.outcome(get), Ok(counting(500, 1)));
    let data = counting(500, 3);
    let put = rig.ask("DB10.DBB0", Order::Put(data.clone()));
    assert_eq!(rig.outcome(put), Ok(Vec::new()));
    assert_eq!(cpu.get(DATA_BLOCK, 10)[..500], data[..]);
    assert_eq!(cpu.get(DATA_BLOCK, 10)[500..], counting(600, 1)[500..]);

    let item = |bits: u32, length: u16| (DATA_BLOCK, 10, bits, length);
    assert_eq!(
        requests_of(&cpu),
        [
            Seen::Read(vec![item(0, 222)]),
            Seen::Read(vec![item(1776, 222)]),
            Seen::Read(vec![item(3552, 56)]),
            Seen::Write(vec![(item(0, 212), data[..212].to_vec())]),
            Seen::Write(vec![(item(1696, 212), data[212..424].to_vec())]),
            Seen::Write(vec![(item(3392, 76), data[424..].to_vec())]),
        ]
    );
}

/// Specification 51 §7 items 2 and 3 and §8 item 2: a data block the CPU does not have is item
/// error 0x0A, `NoSuchObject`, with the text `DB99.DBB0: object does not exist (item error 0x0A)`;
/// a range past the end of DB10, 64 bytes, is 0x05, `AddressOutOfRange`, with the text
/// `DB10.DBB62: address out of range (item error 0x05)`. Each ends its request only: the
/// connection stays open and the next request is answered. The first failure is recorded on the
/// link at once as `request_failed` with the block's path and the address; the second, in the same
/// minute, is counted, and when the minute ends it is recorded with `repeats` 1 (§8 item 2, as
/// for every kind of event). Neither changes the connection's latest error, since a block's error
/// is the block's own. Catches a refusal that ends the connection, a text without the address, a
/// failure that is not recorded, an event at each failure and a block that sets the connection's
/// latest error.
#[test]
fn a_refusal_of_the_cpu_ends_the_request_and_is_recorded() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(DATA_BLOCK, 10, &counting(64, 1));
    let rig = Rig::open(&cpu);

    let missing = rig.ask("DB99.DBB0", Order::Get(4));
    let failure = rig
        .outcome(missing)
        .expect_err("the CPU has no data block 99");
    assert_eq!(failure.cause(), Cause::NoSuchObject);
    assert_eq!(
        failure.text(),
        "DB99.DBB0: object does not exist (item error 0x0A)"
    );
    let past = rig.ask("DB10.DBB62", Order::Get(4));
    let failure = rig
        .outcome(past)
        .expect_err("the range ends past the data block");
    assert_eq!(failure.cause(), Cause::AddressOutOfRange);
    assert_eq!(
        failure.text(),
        "DB10.DBB62: address out of range (item error 0x05)"
    );
    let good = rig.ask("DB10.DBB0", Order::Get(2));
    assert_eq!(rig.outcome(good), Ok(vec![0, 1]));

    assert!(
        rig.shared.lock().opened.is_some(),
        "the connection stays open"
    );
    assert!(
        rig.shared.lock().last_error.is_none(),
        "a block's failure is not the connection's"
    );
    let failed: Vec<_> = rig
        .records()
        .into_iter()
        .filter(|record| record.event == "request_failed")
        .collect();
    assert_eq!(failed.len(), 1, "the second failure is counted: {failed:?}");
    assert_eq!(failed[0].block.as_deref(), Some("Main.Block"));
    assert_eq!(failed[0].address.as_deref(), Some("DB99.DBB0"));
    assert_eq!(failed[0].error, Some("NoSuchObject"));
    assert_eq!(failed[0].repeats, None);

    // A minute and a second later the wait has ended: the second failure is recorded, once.
    let later = rig.shared.lock().take_records(rig.shared.now_ms() + 61_000);
    let counted: Vec<_> = later
        .iter()
        .filter(|record| record.event == "request_failed")
        .collect();
    assert_eq!(counted.len(), 1, "{counted:?}");
    assert_eq!(counted[0].address.as_deref(), Some("DB10.DBB62"));
    assert_eq!(counted[0].error, Some("AddressOutOfRange"));
    assert_eq!(counted[0].repeats, Some(1));
}

/// Specification 51 §7 item 1: an S7-1200 or S7-1500 that does not permit PUT/GET answers every
/// request with the error 0x8104, `NotPermitted`, whose text names the setting to change. A block's
/// request ends with it, the connection stays open, and the same request is answered once the CPU
/// permits it. Catches a header error that ends the connection, and one worded as a point's.
#[test]
fn a_cpu_that_does_not_permit_put_get_refuses_the_request_with_the_setting_to_change() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(DATA_BLOCK, 10, &counting(64, 1));
    let rig = Rig::open(&cpu);
    cpu.behave(|behaviour| behaviour.header_error = Some((0x81, 0x04)));

    let refused = rig.ask("DB10.DBB0", Order::Get(2));
    let failure = rig.outcome(refused).expect_err("PUT/GET is not permitted");
    assert_eq!(failure.cause(), Cause::NotPermitted);
    assert!(
        failure
            .text()
            .starts_with("127.0.0.1 refused the request: function not available (error 0x8104)"),
        "{}",
        failure.text()
    );
    assert!(
        rig.shared.lock().opened.is_some(),
        "the connection stays open"
    );

    cpu.behave(|behaviour| behaviour.header_error = None);
    let allowed = rig.ask("DB10.DBB0", Order::Get(2));
    assert_eq!(rig.outcome(allowed), Ok(vec![0, 1]));
}

/// Specification 51 §6 item 4: a request that comes while the connection is not open fails with
/// `NotConnected`, whose text is `not connected to press1:` and the connection's latest error, here
/// the refusal of the port that nothing listens on; it does not wait for the next attempt, a
/// minute away here. It is recorded as `request_failed`. Catches a request that waits for a
/// connection that does not come, and one that fails without saying why.
#[test]
fn a_request_while_the_connection_is_down_fails_with_not_connected() {
    // Nothing listens on this port, which the test holds to its end, so the first attempt is
    // refused and the worker waits for a minute. Windows reports a refusal only after it has tried
    // the connection again, about 2 s, so the attempt has 10 s; a refusal ends it as soon as the
    // system reports it.
    let refused = trust_test_support::refused_loopback_port();
    let rig = Rig::start(refused.port(), 60_000, 10_000);
    rig.wait_until("the first attempt to fail", |state| {
        state.last_error.is_some()
    });

    let id = rig.ask("DB10.DBB0", Order::Get(2));
    let started = Instant::now();
    let failure = rig.outcome(id).expect_err("nothing is connected");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the request waited {:?}",
        started.elapsed()
    );
    assert_eq!(failure.cause(), Cause::NotConnected);
    assert!(
        failure
            .text()
            .starts_with("not connected to press1: connection refused by 127.0.0.1:"),
        "{}",
        failure.text()
    );
    let failed: Vec<_> = rig
        .records()
        .into_iter()
        .filter(|record| record.event == "request_failed")
        .collect();
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert_eq!(failed[0].error, Some("NotConnected"));
}

/// Specification 51 §6 item 4 and §7: a request that the CPU leaves unanswered fails with
/// `NoAnswer` after the connection's `timeout_ms`, 500 ms here, and the text names the request, the
/// second of the connection after the setup's first; the connection ended, so that it fails with
/// the cause of the connection's latest error. Catches a request that waits for ever and a failure
/// whose cause differs from the connection's.
#[test]
fn a_request_the_cpu_leaves_unanswered_fails_with_no_answer() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(DATA_BLOCK, 10, &counting(64, 1));
    let rig = Rig::open(&cpu);
    cpu.behave(|behaviour| behaviour.silent = true);

    let id = rig.ask("DB10.DBB0", Order::Get(2));
    let failure = rig.outcome(id).expect_err("the CPU answers nothing");
    assert_eq!(failure.cause(), Cause::NoAnswer);
    assert!(
        failure
            .text()
            .starts_with("no answer to request 2 from 127.0.0.1:"),
        "{}",
        failure.text()
    );
    rig.wait_until("the connection to end", |state| state.opened.is_none());
    assert_eq!(
        rig.shared.lock().last_error.as_ref().map(Failure::cause),
        Some(Cause::NoAnswer),
        "the connection's latest error is the request's"
    );
}
