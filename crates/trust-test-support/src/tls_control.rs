//! A runtime's `tls://` control endpoint for the tests of truST's tools (specification 11, 6.8.0b,
//! "One control client"). It presents the fixture certificate `server-cert.pem` of
//! `crates/trust-runtime/tests/fixtures/tls`, which names `localhost`, `127.0.0.1` and `::1`, and
//! answers each request line with the result that the test gives.

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// How long the runtime waits for each connection and for each request line.
const WAIT: Duration = Duration::from_secs(20);

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../trust-runtime/tests/fixtures/tls")
}

fn certificate_chain(name: &str) -> Vec<CertificateDer<'static>> {
    CertificateDer::pem_file_iter(fixtures().join(name))
        .expect("read the fixture certificate")
        .collect::<Result<Vec<_>, _>>()
        .expect("parse the fixture certificate")
}

/// The SHA-256 sum of the fixture certificate `name`, 64 lowercase hexadecimal digits, as
/// specification 11, 6.8.0b defines a certificate's sum.
fn sum_of(name: &str) -> String {
    let chain = certificate_chain(name);
    let digest: [u8; 32] = Sha256::digest(chain[0].as_ref()).into();
    digest.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// The sum of the certificate that the runtime presents.
#[must_use]
pub fn runtime_sum() -> String {
    sum_of("server-cert.pem")
}

/// The sum of another certificate of the fixtures, which the runtime does not present.
#[must_use]
pub fn other_sum() -> String {
    sum_of("other-host-cert.pem")
}

fn server_config() -> Arc<ServerConfig> {
    let key = PrivateKeyDer::from_pem_file(fixtures().join("server-key.pem"))
        .expect("read the fixture key");
    Arc::new(
        ServerConfig::builder_with_provider(
            Arc::new(rustls::crypto::aws_lc_rs::default_provider()),
        )
        .with_safe_default_protocol_versions()
        .expect("TLS versions")
        .with_no_client_auth()
        .with_single_cert(certificate_chain("server-cert.pem"), key)
        .expect("the fixture certificate and its key"),
    )
}

/// A runtime at a `tls://` endpoint on this computer.
pub struct TlsControlRuntime {
    /// Its control endpoint, `tls://127.0.0.1:<port>`.
    pub endpoint: String,
    thread: JoinHandle<Vec<Value>>,
}

impl TlsControlRuntime {
    /// Serves `connections` connections one after the other. Each request line of a connection is
    /// answered with `{"id": <the request's id>, "ok": true, "result": answer(&request)}`. A
    /// connection whose handshake the client gives up counts, without a request.
    ///
    /// # Panics
    ///
    /// The fixture certificate or key does not read, or the operating system gives no local port.
    #[must_use]
    pub fn serve(connections: usize, answer: impl Fn(&Value) -> Value + Send + 'static) -> Self {
        let config = server_config();
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
        listener
            .set_nonblocking(true)
            .expect("a listener that waits with a deadline");
        let endpoint = format!("tls://{}", listener.local_addr().expect("local address"));
        let thread = thread::spawn(move || {
            let mut requests = Vec::new();
            for _ in 0..connections {
                let Some(tcp) = accept(&listener) else {
                    break;
                };
                serve_connection(tcp, Arc::clone(&config), &answer, &mut requests);
            }
            requests
        });
        Self { endpoint, thread }
    }

    /// The requests that the runtime read, in order, once it has served its connections.
    ///
    /// # Panics
    ///
    /// A request line is not JSON.
    #[must_use]
    pub fn requests(self) -> Vec<Value> {
        self.thread.join().expect("the TLS runtime ends")
    }
}

fn accept(listener: &TcpListener) -> Option<TcpStream> {
    let deadline = Instant::now() + WAIT;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                // Windows gives the accepted stream the listener's mode.
                stream.set_nonblocking(false).ok()?;
                return Some(stream);
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return None,
        }
    }
}

fn serve_connection(
    mut tcp: TcpStream,
    config: Arc<ServerConfig>,
    answer: &impl Fn(&Value) -> Value,
    requests: &mut Vec<Value>,
) {
    if tcp.set_read_timeout(Some(WAIT)).is_err() {
        return;
    }
    let Ok(mut connection) = ServerConnection::new(config) else {
        return;
    };
    while connection.is_handshaking() {
        if connection.complete_io(&mut tcp).is_err() {
            return;
        }
    }
    let mut reader = BufReader::new(StreamOwned::new(connection, tcp));
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|read| read > 0) {
        let request: Value = serde_json::from_str(&line).expect("a JSON request line");
        let reply = json!({"id": request["id"], "ok": true, "result": answer(&request)});
        // The client may already have closed the connection.
        let _ = reader.get_mut().write_all(format!("{reply}\n").as_bytes());
        requests.push(request);
        line.clear();
    }
}
