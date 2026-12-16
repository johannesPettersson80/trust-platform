//! The waits of a client's connection (specification 11, 6.5, "Connections that wait for bytes"): the
//! first byte of a request may come until the idle limit, counted from the previous request, runs
//! out, and the rest of the request within the read limit; a connection whose wait ran out is
//! closed, and a write that fails closes it too. Each expected outcome is worked out from those
//! limits.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::super::client_wait::write_or_close;
use super::{config, read_stream_frame, request_frame, services, Harness};
use crate::{AdsTcpServer, AdsTcpServerConfig, CommandId};

fn start(config: AdsTcpServerConfig) -> (AdsTcpServer, TcpStream) {
    let server =
        AdsTcpServer::start(config, services(Arc::new(Harness::new()))).expect("start server");
    let stream = TcpStream::connect(server.local_addr()).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("read timeout");
    (server, stream)
}

fn device_info_request() -> Vec<u8> {
    request_frame(CommandId::ReadDeviceInfo, Vec::new())
        .to_bytes()
        .expect("request bytes")
}

/// Whether the other end closed `stream` within `within`: its read returned no byte, or an error
/// that is no time limit (Windows may report the close of a shut-down connection so).
fn closed_within(stream: &mut TcpStream, within: Duration) -> bool {
    stream.set_read_timeout(Some(within)).expect("read timeout");
    let mut byte = [0_u8; 1];
    match stream.read(&mut byte) {
        Ok(0) => true,
        Ok(_) => panic!("the server sent a byte where it should have closed the connection"),
        Err(error) => !matches!(
            error.kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
        ),
    }
}

/// A client that sends nothing for many read limits, all within the idle limit, is answered on the
/// same connection: the server waits for its next request until the idle limit runs out, in one
/// wait. Read limit 5 ms, idle limit 2 s, a pause of 300 ms between two requests: 60 read limits.
/// Wrong behaviour caught: a connection read again after each read limit ran out, which on Windows
/// can end the read with "Overlapped I/O operation is in progress" and drop the client (checklist
/// G723), and a connection closed when its first read limit ran out.
#[test]
fn a_client_is_answered_on_its_connection_after_a_pause_of_many_read_limits() {
    let mut config = config();
    config.read_timeout = Duration::from_millis(5);
    config.idle_timeout = Duration::from_secs(2);
    let (mut server, mut stream) = start(config);
    let request = device_info_request();

    stream.write_all(&request).expect("first request");
    let first = read_stream_frame(&mut stream);
    thread::sleep(Duration::from_millis(300));
    stream.write_all(&request).expect("second request");
    let second = read_stream_frame(&mut stream);

    assert_eq!(first.header.command_id, CommandId::ReadDeviceInfo);
    assert_eq!(second.header.command_id, CommandId::ReadDeviceInfo);
    assert_eq!(second.header.error_code, 0);
    server.shutdown();
}

/// The rest of a request may take up to the read limit, in all, once its first byte came: with a
/// read limit of 1 s, a request sent in two parts 100 ms apart is answered, and a request whose rest
/// never comes ends the connection when the read limit runs out, long before the idle limit of 30 s
/// (the test waits 5 s). Wrong behaviour caught: the rest of a request awaited until the idle limit,
/// which held a connection for a request that never came, and a request split across two writes
/// refused.
#[test]
fn the_rest_of_a_request_comes_within_the_read_limit_or_the_connection_ends() {
    let mut config = config();
    config.read_timeout = Duration::from_secs(1);
    config.idle_timeout = Duration::from_secs(30);
    let (mut server, mut stream) = start(config);
    let request = device_info_request();
    let (first_part, rest) = request.split_at(10);

    stream.write_all(first_part).expect("first part");
    thread::sleep(Duration::from_millis(100));
    stream.write_all(rest).expect("rest of the request");
    let answer = read_stream_frame(&mut stream);
    stream
        .write_all(first_part)
        .expect("a request whose rest never comes");

    assert_eq!(answer.header.command_id, CommandId::ReadDeviceInfo);
    assert!(
        closed_within(&mut stream, Duration::from_secs(5)),
        "the connection stayed open after the read limit"
    );
    server.shutdown();
}

/// A client that sends nothing after a request is dropped when the idle limit, counted from that
/// request, runs out, also when the read limit is longer, and its connection is shut down at once,
/// although the connection's notification loop sleeps for its cycle: with an idle limit of 300 ms, a
/// read limit of 30 s and a notification cycle of 10 s, the connection ends within the 3 s that the
/// test waits. Wrong behaviour caught: a wait for a request made of read limits, so that the idle
/// limit took effect only when the first read limit ran out (here after 30 s), and a connection
/// left open until the notification loop woke (here after 10 s).
#[test]
fn a_silent_client_is_dropped_at_the_idle_limit_counted_from_its_last_request() {
    let mut config = config();
    config.read_timeout = Duration::from_secs(30);
    config.idle_timeout = Duration::from_millis(300);
    config.min_notification_cycle = Duration::from_secs(10);
    let (mut server, mut stream) = start(config);

    stream
        .write_all(&device_info_request())
        .expect("the last request");
    let answer = read_stream_frame(&mut stream);

    assert_eq!(answer.header.command_id, CommandId::ReadDeviceInfo);
    assert!(
        closed_within(&mut stream, Duration::from_secs(3)),
        "the connection stayed open after the idle limit"
    );
    server.shutdown();
}

/// A write that fails shuts the connection down, so that the request loop, which reads the same
/// connection, ends at once instead of waiting on it for a request. Wrong behaviour caught: a
/// notification whose write failed, or ran out of time, leaving the connection open to the request
/// loop, which on Windows would then read a connection in an indeterminate state.
#[test]
fn a_write_that_fails_shuts_the_connection_down_for_its_reader() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let _client = TcpStream::connect(listener.local_addr().expect("address")).expect("connect");
    let (mut reader, _) = listener.accept().expect("accept");
    let mut writer = reader.try_clone().expect("clone");
    writer.shutdown(Shutdown::Write).expect("no more writes");

    let written = write_or_close(&mut writer, b"notification");

    assert!(!written);
    assert!(
        closed_within(&mut reader, Duration::from_secs(5)),
        "the reader still waited on the connection"
    );
}
