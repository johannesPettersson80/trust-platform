//! The worker's connection never waits with a time limit (specification 11 §6.5, "Connections
//! that wait for bytes"; checklist G507): on Windows a connection whose blocking receive or send
//! ran out of time is in an indeterminate state and should be closed, while the worker keeps its
//! connection from one request to the next.

use std::io::{ErrorKind, Read};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use super::{configure, send};

/// A connection of the worker, configured as the worker configures it, to a server that keeps its
/// end open for `held` and never reads.
fn kept_connection(held: Duration) -> TcpStream {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind the server");
    let address = listener.local_addr().expect("the server's address");
    thread::spawn(move || {
        let (end, _) = listener.accept().expect("accept the worker");
        thread::sleep(held);
        drop(end);
    });
    let opened = TcpStream::connect(address).expect("connect to the server");
    configure(opened).expect("configure the connection")
}

/// A configured connection has no receive or send time limit, and a read of it while nothing came
/// returns at once that nothing came; the server keeps its end open for 2 s, so a blocking read
/// would end only then, with the end of the connection. Wrong behaviour caught: the worker that
/// read its connection with a time limit and read it again after the limit ran out (on Windows,
/// `Overlapped I/O operation is in progress`, os error 997, and a dropped connection), and a
/// blocking read that holds the worker while a stop or a deadline waits.
#[test]
fn a_kept_connection_is_read_without_a_time_limit_and_without_waiting() {
    let mut open = kept_connection(Duration::from_secs(2));
    assert_eq!(open.read_timeout().expect("read time limit"), None);
    assert_eq!(open.write_timeout().expect("write time limit"), None);

    let started = Instant::now();
    let mut incoming = [0_u8; 16];
    let read = open.read(&mut incoming);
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

/// A request that the connection does not take, as the server reads nothing and its buffers are
/// full, fails with the time limit of the exchange, 200 ms, and not before: the worker looks again
/// while the connection takes no byte. Wrong behaviour caught: a request failed as soon as the
/// connection's buffer is full, and a request that holds the worker past its time limit.
#[test]
fn a_request_that_the_connection_does_not_take_fails_at_the_time_limit() {
    let mut open = kept_connection(Duration::from_secs(5));
    let request = vec![0_u8; 64 * 1024 * 1024];
    let timeout = Duration::from_millis(200);

    let started = Instant::now();
    let error = send(&mut open, &request, timeout).expect_err("the server reads nothing");
    let took = started.elapsed();
    assert_eq!(error.kind(), ErrorKind::TimedOut, "{error}");
    assert_eq!(
        error.to_string(),
        "the server took no more of the request within 200 ms"
    );
    assert!(took >= timeout, "{took:?}");
    assert!(took < Duration::from_secs(4), "{took:?}");
}
