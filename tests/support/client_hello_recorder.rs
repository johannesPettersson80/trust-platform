// The key exchange groups that a TLS client offers, as a listener on 127.0.0.1 reads them from the
// ClientHello that opens the client's handshake (specification 11, 6.9.6). The tests of each crate
// whose TLS clients specification 11 names include this file. They hold under nextest, which runs
// each test in its own process, as CI does: in one process shared by many tests, as `cargo test`
// runs them, a provider that another test installed for the whole process could stand in for a
// client that names none.

/// The key exchange groups that every rustls client of truST offers, in its order of preference
/// (specification 11, 6.9.6): the hybrid post-quantum X25519MLKEM768 first, then X25519, secp256r1
/// and secp384r1. A client on rustls's ring provider offers the last three only, and one on
/// aws-lc-rs without rustls's `prefer-post-quantum` feature offers the hybrid last.
pub(crate) const OFFERED_GROUPS: [rustls::NamedGroup; 4] = [
    rustls::NamedGroup::X25519MLKEM768,
    rustls::NamedGroup::X25519,
    rustls::NamedGroup::secp256r1,
    rustls::NamedGroup::secp384r1,
];

/// A listener on 127.0.0.1 that takes one connection, reads the ClientHello that opens its TLS
/// handshake and closes the connection without an answer, unless it was started to give one, so
/// that the client's request fails after the client has offered its key exchange groups.
pub(crate) struct ClientHelloRecorder {
    address: std::net::SocketAddr,
    offered: std::thread::JoinHandle<Result<Vec<rustls::NamedGroup>, String>>,
}

impl ClientHelloRecorder {
    /// Starts the recorder on a port that the system chooses. It waits 10 seconds for a client and
    /// as long again for the client's ClientHello.
    pub(crate) fn start() -> Self {
        Self::start_with(Ok::<_, String>, drop)
    }

    /// Starts the recorder for a protocol that speaks before its TLS handshake, as PostgreSQL and
    /// SQL Server do: `open` takes the client's connection, answers what the client says first,
    /// and gives what the handshake's TLS records are read from; `answer` then takes that, once the
    /// ClientHello is read, and may answer the ClientHello before the connection closes.
    pub(crate) fn start_with<R: std::io::Read>(
        open: impl FnOnce(std::net::TcpStream) -> Result<R, String> + Send + 'static,
        answer: impl FnOnce(R) + Send + 'static,
    ) -> Self {
        let listener =
            std::net::TcpListener::bind("127.0.0.1:0").expect("the recorder's listener");
        let address = listener.local_addr().expect("the recorder's address");
        let offered = std::thread::spawn(move || read_client_hello(&listener, open, answer));
        Self { address, offered }
    }

    /// The address that the recorder listens on.
    pub(crate) fn address(&self) -> std::net::SocketAddr {
        self.address
    }

    /// The key exchange groups that the client's ClientHello offered, in the client's order.
    ///
    /// # Panics
    ///
    /// When no client connected, or the client sent no ClientHello, within the recorder's wait.
    pub(crate) fn offered(self) -> Vec<rustls::NamedGroup> {
        self.offered
            .join()
            .expect("the recorder's thread")
            .unwrap_or_else(|reason| panic!("no ClientHello was recorded: {reason}"))
    }
}

/// The key exchange groups of the ClientHello on the first connection to `listener`, read from
/// what `open` gives of that connection, which `answer` then takes.
fn read_client_hello<R: std::io::Read>(
    listener: &std::net::TcpListener,
    open: impl FnOnce(std::net::TcpStream) -> Result<R, String>,
    answer: impl FnOnce(R),
) -> Result<Vec<rustls::NamedGroup>, String> {
    let patience = std::time::Duration::from_secs(10);
    let deadline = std::time::Instant::now() + patience;
    listener
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;
    let stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    && std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(error) => return Err(format!("no client connected: {error}")),
        }
    };
    // A connection from a listener that does not block may not block either on some systems.
    stream
        .set_nonblocking(false)
        .map_err(|error| error.to_string())?;
    stream
        .set_read_timeout(Some(patience))
        .map_err(|error| error.to_string())?;
    let mut records = open(stream)?;
    let mut acceptor = rustls::server::Acceptor::default();
    let groups = loop {
        match acceptor.read_tls(&mut records) {
            Ok(0) => return Err("the client closed the connection before its ClientHello".into()),
            Ok(_) => {}
            Err(error) => return Err(format!("the ClientHello did not come: {error}")),
        }
        match acceptor.accept() {
            Ok(Some(accepted)) => {
                let client_hello = accepted.client_hello();
                break client_hello.named_groups().unwrap_or_default().to_vec();
            }
            Ok(None) => {}
            Err((error, _)) => return Err(format!("the client sent no ClientHello: {error}")),
        }
    };
    answer(records);
    Ok(groups)
}
