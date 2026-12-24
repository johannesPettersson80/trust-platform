//! EtherNet/IP connection failures before and during registration (specification 50 §7).

use std::net::TcpListener;

use trust_enip::cause::Cause;

use super::*;

/// Keep the controller end so a test can reset it before a particular operation.
fn connected() -> (Session, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let target = Target {
        host: address.ip().to_string(),
        port: address.port(),
        slot: 0,
    };
    let stream = TcpStream::connect(address).unwrap();
    let (controller, _) = listener.accept().unwrap();
    controller
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let session = Session::connected(stream, &target, Duration::from_secs(5)).unwrap();
    (session, controller)
}

/// Catches a first refused update leaving registration with an unbounded read or write.
#[test]
fn registration_starts_with_both_timeouts() {
    let (session, _controller) = connected();
    assert!(session.stream.read_timeout().unwrap().is_some());
    assert!(session.stream.write_timeout().unwrap().is_some());
}

/// A trailing byte can hide the end of the stream forever. The idle check must fail without
/// consuming it, even before the peer closes (specification 50 §5).
#[test]
fn an_idle_session_probes_a_silent_peer_and_rejects_unsolicited_bytes() {
    let (session, mut controller) = connected();
    let socket = socket2::SockRef::from(&session.stream);
    assert!(socket.keepalive().unwrap());
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        assert_eq!(
            socket.tcp_keepalive_time().unwrap(),
            Duration::from_secs(30)
        );
        assert_eq!(
            socket.tcp_keepalive_interval().unwrap(),
            Duration::from_secs(5)
        );
        assert_eq!(socket.tcp_keepalive_retries().unwrap(), 3);
    }
    session.check_idle().expect("an open, quiet socket");
    controller.write_all(&[0x41]).unwrap();
    assert_eq!(session.stream.peek(&mut [0]).unwrap(), 1);
    assert_eq!(
        session.check_idle().unwrap_err().cause(),
        Cause::ConnectionLost
    );
    controller.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(session.stream.peek(&mut [0]).unwrap(), 1);
    assert_eq!(
        session.check_idle().unwrap_err().cause(),
        Cause::ConnectionLost
    );

    let (session, controller) = connected();
    controller.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(session.stream.peek(&mut [0]).unwrap(), 0);
    assert_eq!(
        session.check_idle().unwrap_err().cause(),
        Cause::ConnectionLost
    );
}

/// Catches the write timeout update reporting `Other` on macOS before `RegisterSession` can
/// discover that the controller reset the connection.
#[test]
fn a_reset_before_sending_registration_is_connection_lost() {
    let (mut session, controller) = connected();
    trust_test_support::reset_connection(controller);
    thread::sleep(Duration::from_millis(200));
    let deadline = Instant::now() + session.timeout;
    let failure = session.register(deadline).unwrap_err();
    assert_eq!(failure.cause(), Cause::ConnectionLost, "{failure:?}");
}

/// Catches the read timeout update hiding a reset as `Other` after the request was sent.
#[test]
fn a_reset_before_reading_the_reply_is_connection_lost() {
    let (mut session, mut controller) = connected();
    let deadline = Instant::now() + session.timeout;
    let length = encap::register_session(&mut session.buffer, [0; 8]).unwrap();
    session.send(length, deadline).unwrap();
    // The 24-byte encapsulation header and four bytes of registration data (§2).
    controller.read_exact(&mut [0; 28]).unwrap();
    trust_test_support::reset_connection(controller);
    thread::sleep(Duration::from_millis(200));
    let failure = session.read_frame(deadline).unwrap_err();
    assert_eq!(failure.cause(), Cause::ConnectionLost, "{failure:?}");
}

/// Catches suppressing other socket option failures, including a locally invalid duration.
#[test]
fn only_einval_keeps_the_previous_timeout() {
    const DENIED: i32 = if cfg!(windows) { 10_013 } else { 13 };
    let (session, _controller) = connected();
    let deadline = Instant::now() + session.timeout;
    session
        .update_timeout(deadline, |_, _| {
            let code = if cfg!(windows) { 10_022 } else { 22 };
            Err(io::Error::from_raw_os_error(code))
        })
        .unwrap();
    let failure = session
        .update_timeout(deadline, |_, _| Err(io::ErrorKind::InvalidInput.into()))
        .unwrap_err();
    assert_eq!(failure.cause(), Cause::Other);
    let failure = session
        .update_timeout(deadline, |_, _| Err(io::Error::from_raw_os_error(DENIED)))
        .unwrap_err();
    assert_eq!(failure.cause(), Cause::Other);
    assert!(failure.text().ends_with(&format!("(os error {DENIED})")));
}
