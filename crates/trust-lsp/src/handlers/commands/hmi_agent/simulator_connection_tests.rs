//! Tests of the simulator journey's connection (specification 43, AT-08): every exchange reaches
//! only this computer without looking a host name up, and ends at its one deadline, also when a
//! TLS read waits on several socket reads.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tower_lsp::lsp_types::Url;

use super::{addresses, Bounded, SLICE};

fn url(text: &str) -> Url {
    Url::parse(text).expect("a web address")
}

fn address(text: &str) -> SocketAddr {
    text.parse().expect("a socket address")
}

/// Catches: `localhost` looked up through the system, which can wait without a bound, instead of
/// tried as 127.0.0.1 and then [::1]; and a host other than this computer reached.
#[test]
fn localhost_is_this_computers_two_addresses_and_no_name_is_looked_up() {
    assert_eq!(
        addresses(&url("http://localhost:8080")).expect("localhost"),
        [address("127.0.0.1:8080"), address("[::1]:8080")]
    );
    assert_eq!(
        addresses(&url("https://LOCALHOST")).expect("localhost, any case"),
        [address("127.0.0.1:443"), address("[::1]:443")]
    );
    assert_eq!(
        addresses(&url("http://[::1]:9")).expect("an IPv6 address"),
        [address("[::1]:9")]
    );
    assert_eq!(
        addresses(&url("http://127.0.0.1")).expect("an IPv4 address"),
        [address("127.0.0.1:80")]
    );
    let refused = addresses(&url("http://simulator.example:8080")).expect_err("a host name");
    assert_eq!(refused.kind(), io::ErrorKind::InvalidInput);
}

/// Reads as a TLS stream does: one read gives only a whole record of `size` bytes, however many
/// socket reads that takes, and gives up at the first socket read that would block, keeping the
/// bytes it has (OpenSSL's `SSL_read`).
struct Records<R> {
    inner: R,
    size: usize,
    record: Vec<u8>,
}

impl<R: Read> Read for Records<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        while self.record.len() < self.size {
            let mut chunk = [0_u8; 64];
            let read = self.inner.read(&mut chunk)?;
            if read == 0 {
                return Ok(0);
            }
            self.record.extend_from_slice(&chunk[..read]);
        }
        let given = buffer.len().min(self.record.len());
        buffer[..given].copy_from_slice(&self.record[..given]);
        self.record.drain(..given);
        Ok(given)
    }
}

/// Catches: a deadline kept only per socket read, which a peer that sends a record a byte at a time,
/// each within the read's wait, outlasts for as long as it likes: one read of a 400-byte record at a
/// byte every 5 ms would take two seconds. It ends at the 300 ms deadline, as `WouldBlock`, which a
/// TLS stream takes for "try again" before its caller sees the deadline passed.
#[test]
fn a_read_made_of_many_socket_reads_ends_at_the_deadline() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a listener");
    let port = listener.local_addr().expect("its address").port();
    thread::spawn(move || {
        let Ok((mut peer, _)) = listener.accept() else {
            return;
        };
        while peer.write_all(b"x").is_ok() {
            thread::sleep(Duration::from_millis(5));
        }
    });
    let tcp = TcpStream::connect(("127.0.0.1", port)).expect("a connection");
    let started = Instant::now();
    let not_cancelled = Arc::new(AtomicBool::new(false));
    let bounded = Bounded::new(tcp, started + Duration::from_millis(300), not_cancelled)
        .expect("a non-blocking connection");
    let mut records = Records {
        inner: bounded,
        size: 400,
        record: Vec::new(),
    };
    let error = records
        .read(&mut [0_u8; 16])
        .expect_err("no whole record arrives in time");
    let took = started.elapsed();
    assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
    assert!(
        took < Duration::from_millis(300) + SLICE * 3,
        "ended after {took:?}"
    );
    assert!(
        records.record.len() >= 2,
        "one read took several socket reads"
    );
}

/// Specification 11 §6.5, "Connections that wait for bytes" (checklist G507): the connection's
/// socket has no receive or send time limit, and a read while nothing came waits a slice by looking
/// at the socket again, then gives `WouldBlock`, which a TLS stream takes for "try again"; the
/// simulator keeps its end open for 2 s, so a blocking read would end only then, with the end of
/// the connection. Catches: a socket read with a time limit and read again after the limit ran
/// out, which leaves a Windows connection in an indeterminate state (and Windows reports the wait
/// that ran out as `TimedOut`, which a TLS stream takes for a failure), and a blocking read.
#[test]
fn a_read_waits_a_slice_without_a_time_limit_on_the_socket() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a listener");
    let port = listener.local_addr().expect("its address").port();
    thread::spawn(move || {
        let Ok((peer, _)) = listener.accept() else {
            return;
        };
        thread::sleep(Duration::from_secs(2));
        drop(peer);
    });
    let tcp = TcpStream::connect(("127.0.0.1", port)).expect("a connection");
    let not_cancelled = Arc::new(AtomicBool::new(false));
    let mut bounded = Bounded::new(tcp, Instant::now() + Duration::from_secs(10), not_cancelled)
        .expect("a non-blocking connection");
    assert_eq!(bounded.tcp.read_timeout().expect("read time limit"), None);
    assert_eq!(bounded.tcp.write_timeout().expect("write time limit"), None);

    let started = Instant::now();
    let error = bounded
        .read(&mut [0_u8; 16])
        .expect_err("nothing comes within a slice");
    let took = started.elapsed();
    assert_eq!(error.kind(), io::ErrorKind::WouldBlock, "{error}");
    assert!(took >= SLICE, "ended after {took:?}");
    assert!(took < Duration::from_secs(1), "ended after {took:?}");
}

/// The key exchange groups that the connection's TLS offers, as a test listener reads them
/// (specification 11, 6.9.6).
mod client_hello_recorder {
    include!("../../../../../../tests/support/client_hello_recorder.rs");
}

/// Specification 11, 6.9.6: the connection to an `https` simulator offers the hybrid post-quantum
/// key exchange X25519MLKEM768 first, then X25519, secp256r1 and secp384r1. Catches a connection on
/// the platform's own TLS library, whose groups differ from system to system (checklist G449b).
#[test]
fn an_https_simulator_connection_offers_the_hybrid_post_quantum_key_exchange_first() {
    use client_hello_recorder::{ClientHelloRecorder, OFFERED_GROUPS};

    let recorder = ClientHelloRecorder::start();
    let deadline = Instant::now() + Duration::from_secs(10);
    let connected = super::connect(
        &url(&format!("https://{}", recorder.address())),
        deadline,
        &Arc::new(AtomicBool::new(false)),
    );
    assert!(connected.is_err(), "the recorder answers no handshake");
    assert_eq!(recorder.offered(), OFFERED_GROUPS);
}
