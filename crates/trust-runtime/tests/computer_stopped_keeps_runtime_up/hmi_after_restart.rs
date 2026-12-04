//! The web HMI across a stop and a start of the program (specification 34 STATE-08; specification
//! 39 §18 phase 5): the program that a `restart` from Stopped loads anew serves the screens of the
//! runtime's web interface, as the program before it did.

use std::io::ErrorKind;
use std::net::TcpStream;
use std::time::Instant;

use tungstenite::{Message, WebSocket};

use super::*;

/// Opens the value stream of the example's page `overview`, which shows `P1.Counter`. A read that
/// gets no message within half a second returns, so that a quiet stream is noticed in bounded time.
fn open_overview(base: &str) -> WebSocket<TcpStream> {
    let address = base.trim_start_matches("http://");
    let stream = TcpStream::connect(address).expect("connect to the web server");
    stream
        .set_read_timeout(Some(Duration::from_millis(500)))
        .expect("a read timeout");
    let (socket, _) = tungstenite::client(format!("ws://{address}/ws/hmi?page=overview"), stream)
        .expect("the stream opens");
    socket
}

/// The first two counts of `P1.Counter` that differ, as the stream sends them within `WAIT` to a
/// page whose program runs, or every count that it sent when it sent no second one.
fn changing_counts(socket: &mut WebSocket<TcpStream>) -> Result<(i64, i64), Vec<i64>> {
    let started = Instant::now();
    let mut counts = Vec::new();
    while started.elapsed() < WAIT {
        let text = match socket.read() {
            Ok(Message::Text(text)) => text,
            Ok(_) => continue,
            Err(tungstenite::Error::Io(error))
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                continue
            }
            Err(error) => panic!("the stream fails: {error}"),
        };
        let message: Value = serde_json::from_str(text.as_str()).expect("a JSON message");
        if let Some(count) = message["values"]["P1.Counter"]["value"].as_i64() {
            if let Some(&first) = counts.first()
                && first != count
            {
                return Ok((first, count));
            }
            counts.push(count);
        }
    }
    Err(counts)
}

#[test]
fn the_web_hmi_shows_the_values_of_the_program_started_again() {
    // Specification 34 STATE-08 and specification 39 §18 phase 5: a `restart` from Stopped loads
    // the installed program anew, as after every deployment, and that program's `Hmi.Display`
    // calls serve the screens of the runtime's web interface. The example's page shows
    // `P1.Counter`, which counts every scan, so its stream sends a new count after each call.
    // Wrong behaviour (G447): after the restart the stream sends the stopped program's last count
    // once and then nothing, so the page shows that count as stale until the process starts again.
    let runtime = ExampleRuntime::new(EXAMPLE).web().start();
    let base = runtime.web_base();
    if let Err(counts) = changing_counts(&mut open_overview(&base)) {
        panic!("the page shows the running program's count: {counts:?}");
    }

    stop_the_program(&runtime);
    start_the_program(&runtime);
    if let Err(counts) = changing_counts(&mut open_overview(&base)) {
        panic!(
            "the page shows the count of the program started again: the stream sent {counts:?} \
             within {WAIT:?}\n{}",
            runtime.diagnostics()
        );
    }
}
