//! The client's TLS to a `tls://` endpoint against a scripted runtime that serves TLS with the
//! fixture certificates of `crates/trust-runtime/tests/fixtures/tls` (specification 11, 6.8.0b).
//! A certificate's sum is, by the specification, the SHA-256 of its DER bytes as 64 lowercase
//! hexadecimal digits; the tests work it out from the PEM files, not with the code under test.

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{parse_certificate_sha256, ControlClient, ControlEndpoint, ControlError};

const TIMEOUT: Duration = Duration::from_secs(5);

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../trust-runtime/tests/fixtures/tls")
}

/// A private key that belongs to none of the fixture certificates: the example key of the
/// vendored HTTP server.
fn another_key() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/tiny_http/examples/ssl-key.pem")
}

fn certificate_chain(name: &str) -> Vec<CertificateDer<'static>> {
    CertificateDer::pem_file_iter(fixtures().join(name))
        .expect("read the certificate")
        .collect::<Result<Vec<_>, _>>()
        .expect("parse the certificate")
}

fn lowercase_hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// The sum of the fixture certificate `name`: the SHA-256 of its DER bytes (6.8.0b).
fn sum_of(name: &str) -> String {
    let chain = certificate_chain(name);
    let digest: [u8; 32] = Sha256::digest(chain[0].as_ref()).into();
    lowercase_hex(&digest)
}

/// Presents the certificate chain whatever key signs for it, as a server that holds another key
/// than the certificate's does.
#[derive(Debug)]
struct Presents(Arc<CertifiedKey>);

impl ResolvesServerCert for Presents {
    fn resolve(&self, _client_hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
}

fn server_config(certificate: &str, key: &Path) -> Arc<ServerConfig> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let key = PrivateKeyDer::from_pem_file(key).expect("read the key");
    let signing_key = provider
        .key_provider
        .load_private_key(key)
        .expect("a signing key");
    let certified = CertifiedKey::new(certificate_chain(certificate), signing_key);
    Arc::new(
        ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("TLS versions")
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(Presents(Arc::new(certified)))),
    )
}

/// A runtime that serves TLS to one connection: it completes the handshake, answers each request
/// line with `{"id":<the request's id>,"ok":true,"result":{"state":"running"}}`, and gives back
/// the requests it read. A handshake that fails ends it without a request.
struct TlsRuntime {
    /// Its control endpoint, `tls://127.0.0.1:<port>`.
    endpoint: String,
    thread: JoinHandle<Vec<Value>>,
}

impl TlsRuntime {
    fn endpoint(&self) -> ControlEndpoint {
        ControlEndpoint::parse(&self.endpoint).expect("a control endpoint")
    }

    /// The requests that the runtime read; waits until the client has closed the connection.
    fn requests(self) -> Vec<Value> {
        self.thread.join().expect("the TLS runtime ends")
    }
}

fn serve(certificate: &str, key: &Path) -> TlsRuntime {
    let config = server_config(certificate, key);
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let endpoint = format!("tls://{}", listener.local_addr().expect("local address"));
    let thread = thread::spawn(move || {
        let (mut tcp, _) = listener.accept().expect("accept the client");
        tcp.set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a read timeout");
        let mut connection = ServerConnection::new(config).expect("a server connection");
        while connection.is_handshaking() {
            if connection.complete_io(&mut tcp).is_err() {
                return Vec::new();
            }
        }
        answer_requests(StreamOwned::new(connection, tcp))
    });
    TlsRuntime { endpoint, thread }
}

fn answer_requests(stream: StreamOwned<ServerConnection, TcpStream>) -> Vec<Value> {
    let mut reader = BufReader::new(stream);
    let mut received = Vec::new();
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|read| read > 0) {
        let request: Value = serde_json::from_str(&line).expect("a JSON request line");
        let answer = json!({"id": request["id"], "ok": true, "result": {"state": "running"}});
        // The client may already have given up on this answer.
        let _ = reader.get_mut().write_all(format!("{answer}\n").as_bytes());
        received.push(request);
        line.clear();
    }
    received
}

fn transport_message(error: &ControlError) -> &str {
    match error {
        ControlError::Transport { message, .. } => message,
        other => panic!("a transport failure was expected: {other:?}"),
    }
}

#[test]
fn pinned_client_trusts_the_certificate_with_that_sum() {
    // The runtime's self-signed certificate is trusted by its sum alone, and the request goes over
    // the TLS connection with the token. Catches a client that cannot trust a self-signed
    // certificate by its sum, or that sends the token in another place than `tcp://` does.
    let runtime = serve("server-cert.pem", &fixtures().join("server-key.pem"));
    let mut client = ControlClient::connect_pinned(
        &runtime.endpoint(),
        Some("T0K3N"),
        TIMEOUT,
        &sum_of("server-cert.pem"),
    )
    .expect("the certificate with the pinned sum is trusted");
    assert_eq!(
        client.request("status", None).expect("status"),
        json!({"state": "running"})
    );
    drop(client);
    let requests = runtime.requests();
    assert_eq!(requests.len(), 1, "{requests:?}");
    assert_eq!(requests[0]["type"], "status");
    assert_eq!(requests[0]["auth"], "T0K3N");
}

#[test]
fn pinned_client_compares_the_sum_without_case() {
    // Specification 11, 6.8.0b: the sum is compared without case. Catches a client that refuses
    // the sum that a person typed in capitals.
    let runtime = serve("server-cert.pem", &fixtures().join("server-key.pem"));
    let sum = sum_of("server-cert.pem").to_ascii_uppercase();
    ControlClient::connect_pinned(&runtime.endpoint(), None, TIMEOUT, &sum)
        .expect("the sum in capitals is the same sum");
}

#[test]
fn pinned_client_checks_nothing_else_of_the_certificate() {
    // A self-signed certificate has no issuer to check, and the pin replaces every other check:
    // `other-host-cert.pem` names `db.plant.example`, not the address that the client connects to,
    // and `not-yet-valid-cert.pem` is valid from the year 9000. Catches a pin that still checks
    // the name or the dates, which a runtime that is reached by its address could not satisfy.
    for certificate in ["other-host-cert.pem", "not-yet-valid-cert.pem"] {
        let runtime = serve(certificate, &fixtures().join("server-key.pem"));
        let mut client =
            ControlClient::connect_pinned(&runtime.endpoint(), None, TIMEOUT, &sum_of(certificate))
                .unwrap_or_else(|error| panic!("{certificate} with its own sum: {error}"));
        client.request("status", None).expect("status");
    }
}

#[test]
fn pinned_client_refuses_another_certificate() {
    // The runtime presents `server-cert.pem`, and the client expects the sum of
    // `other-host-cert.pem`: the refusal is the specification's text with both sums, 64 lowercase
    // hexadecimal digits each, and no request reaches the runtime. Catches a client that trusts a
    // certificate whose sum differs, and one that words the refusal differently.
    let runtime = serve("server-cert.pem", &fixtures().join("server-key.pem"));
    let presented = sum_of("server-cert.pem");
    let expected = sum_of("other-host-cert.pem");
    assert_ne!(presented, expected, "the fixtures hold two certificates");
    let error = ControlClient::connect_pinned(
        &runtime.endpoint(),
        Some("T0K3N"),
        TIMEOUT,
        &expected.to_ascii_uppercase(),
    )
    .expect_err("another certificate is refused");
    assert_eq!(
        error.to_string(),
        format!(
            "the runtime's certificate is {presented}, not the expected {expected}; \
             check the computer before you trust it"
        )
    );
    assert!(runtime.requests().is_empty(), "no request reaches it");
}

#[test]
fn pinned_client_still_verifies_the_handshake_signature() {
    // A server that presents the pinned certificate but signs with another key is not the runtime:
    // the certificate is public, only the holder of its key can sign the handshake. Catches a pin
    // that accepts the certificate and skips the signature, which anyone who has seen the
    // certificate could then impersonate.
    let runtime = serve("server-cert.pem", &another_key());
    let error = ControlClient::connect_pinned(
        &runtime.endpoint(),
        Some("T0K3N"),
        TIMEOUT,
        &sum_of("server-cert.pem"),
    )
    .expect_err("a server without the certificate's key is refused");
    let message = transport_message(&error);
    assert!(
        message.contains("the TLS handshake") && !message.starts_with("the runtime's certificate"),
        "{message}"
    );
    assert!(runtime.requests().is_empty(), "no request reaches it");
}

#[test]
fn unpinned_client_refuses_a_self_signed_certificate() {
    // Without a sum the client verifies the certificate against the computer's roots and the host
    // name, as HTTPS does; a self-signed certificate is in no root store. Catches an unpinned
    // client that trusts whatever certificate it is shown.
    let runtime = serve("server-cert.pem", &fixtures().join("server-key.pem"));
    let error = ControlClient::connect(&runtime.endpoint(), Some("T0K3N"), TIMEOUT)
        .expect_err("a self-signed certificate is refused");
    let message = transport_message(&error);
    assert!(message.contains("invalid peer certificate"), "{message}");
    assert!(runtime.requests().is_empty(), "no request reaches it");
}

/// A known runtimes file of its own for a test, holding `text`, in a folder of its own.
fn known_runtimes(text: &str) -> PathBuf {
    let folder = trust_test_support::unique_temp_path("trust-runtime-client-known");
    std::fs::create_dir_all(&folder).expect("create the folder");
    let file = folder.join("known_runtimes");
    std::fs::write(&file, text).expect("write the known runtimes");
    file
}

#[test]
fn a_client_without_a_sum_pins_the_sum_that_the_known_runtimes_record_for_the_endpoint() {
    // Specification 11, 6.8.0b, "The client" and "Known runtimes": every client given a `tls://`
    // endpoint and no sum pins the sum of the endpoint's last line, so that the language server,
    // the debugger and Control Studio reach an installed runtime as `ctl` does. Catches a client
    // that reads no file (the self-signed certificate is then refused as by HTTPS), one that takes
    // the line of another endpoint or a comment, one that trusts the certificate whatever the line
    // says, and one that pins only for its first connection.
    let presented = sum_of("server-cert.pem");
    let other = sum_of("other-host-cert.pem");

    let runtime = serve("server-cert.pem", &fixtures().join("server-key.pem"));
    let file = known_runtimes(&format!(
        "{} {other}\n{} {}\n",
        runtime.endpoint,
        runtime.endpoint,
        presented.to_ascii_uppercase()
    ));
    let mut client =
        ControlClient::connect_known(&runtime.endpoint(), Some("T0K3N"), TIMEOUT, Some(&file))
            .expect("the recorded certificate is trusted");
    assert_eq!(
        client.pinned_certificate.as_deref(),
        Some(presented.as_str())
    );
    assert_eq!(
        client.request("status", None).expect("status"),
        json!({"state": "running"})
    );
    drop(client);
    assert_eq!(runtime.requests().len(), 1);

    let runtime = serve("server-cert.pem", &fixtures().join("server-key.pem"));
    std::fs::write(&file, format!("{} {other}\n", runtime.endpoint))
        .expect("write the known runtimes");
    let error = ControlClient::connect_known(&runtime.endpoint(), None, TIMEOUT, Some(&file))
        .expect_err("a certificate that the line does not name is refused");
    assert_eq!(
        error.to_string(),
        format!(
            "the runtime's certificate is {presented}, not the expected {other}; \
             check the computer before you trust it"
        )
    );
    assert!(runtime.requests().is_empty(), "no request reaches it");

    let runtime = serve("server-cert.pem", &fixtures().join("server-key.pem"));
    std::fs::write(
        &file,
        format!(
            "# {} {presented}\ntls://127.0.0.1:1 {presented}\n",
            runtime.endpoint
        ),
    )
    .expect("write the known runtimes");
    let error = ControlClient::connect_known(&runtime.endpoint(), None, TIMEOUT, Some(&file))
        .expect_err("without a line of its endpoint the certificate is verified as by HTTPS");
    assert!(
        transport_message(&error).contains("invalid peer certificate"),
        "{error}"
    );
    assert!(runtime.requests().is_empty(), "no request reaches it");
    if let Some(folder) = file.parent() {
        std::fs::remove_dir_all(folder).ok();
    }
}

#[test]
fn a_missing_known_runtimes_file_leaves_the_client_unpinned() {
    // Catches a client that fails, or trusts the certificate, when truST's data folder holds no
    // known runtimes yet, as on a computer where nothing was installed.
    let runtime = serve("server-cert.pem", &fixtures().join("server-key.pem"));
    let missing = trust_test_support::unique_temp_path("trust-runtime-client-no-known");
    let error = ControlClient::connect_known(
        &runtime.endpoint(),
        None,
        TIMEOUT,
        Some(&missing.join("known_runtimes")),
    )
    .expect_err("a self-signed certificate is refused");
    assert!(
        transport_message(&error).contains("invalid peer certificate"),
        "{error}"
    );
    assert!(runtime.requests().is_empty(), "no request reaches it");
}

#[test]
fn a_certificate_sum_is_64_hexadecimal_digits_and_is_checked_before_connecting() {
    // Nothing listens at the endpoint: a sum that is checked after the connection attempt would
    // fail as a refused connection. Catches a malformed sum that is accepted, and one that is
    // reported as a network failure.
    let endpoint = ControlEndpoint::parse("tls://127.0.0.1:1").expect("a control endpoint");
    let malformed = [
        String::new(),
        "abc".to_string(),
        "a".repeat(63),
        "a".repeat(65),
        "g".repeat(64),
    ];
    for sum in &malformed {
        let error = ControlClient::connect_pinned(&endpoint, None, TIMEOUT, sum)
            .expect_err("a malformed sum is refused");
        assert_eq!(
            error.to_string(),
            "a certificate sum is 64 hexadecimal digits",
            "{sum:?}"
        );
    }
    let sum = "0123456789ABCDEFabcdef0123456789ABCDEFabcdef0123456789ABCDEFabcd";
    assert_eq!(
        parse_certificate_sha256(sum).as_deref(),
        Some("0123456789abcdefabcdef0123456789abcdefabcdef0123456789abcdefabcd")
    );
    assert_eq!(parse_certificate_sha256(&format!(" {}", &sum[..63])), None);
}

#[test]
fn a_sum_pins_nothing_on_an_endpoint_without_tls() {
    // A `tcp://` connection that looked pinned would deceive its caller. Catches a client that
    // connects without TLS when it was given a sum.
    let endpoint = ControlEndpoint::parse("tcp://127.0.0.1:1").expect("a control endpoint");
    let error = ControlClient::connect_pinned(&endpoint, None, TIMEOUT, &"a".repeat(64))
        .expect_err("a sum on a tcp:// endpoint is refused");
    assert_eq!(
        error.to_string(),
        "a certificate sum pins the certificate of a tls:// endpoint, and tcp://127.0.0.1:1 has none"
    );
}

#[test]
fn a_tls_endpoint_takes_a_host_name_and_displays_as_it_was_given() {
    // Specification 11, 6.8.0b: the client takes a host name as well as an address. Catches a
    // parser that wants a numeric address, and a display that changes the scheme.
    for text in [
        "tls://plc.local:4850",
        "tls://192.168.7.2:4850",
        "tls://[::1]:4850",
    ] {
        let endpoint = ControlEndpoint::parse(text).expect("a tls endpoint");
        assert_eq!(
            endpoint,
            ControlEndpoint::Tls(text["tls://".len()..].to_string())
        );
        assert_eq!(endpoint.to_string(), text);
    }
    for text in [
        "TLS://plc.local:4850",
        " tls://plc.local:4850",
        "tls://",
        "tls://  ",
    ] {
        assert_eq!(ControlEndpoint::parse(text), None, "{text:?}");
    }
}

#[test]
fn a_tools_connection_trusts_the_sum_it_was_given_and_refuses_another() {
    // Specification 11, 6.8.0b "One control client": every tool opens its connection through the
    // client's one entry point, which trusts a `tls://` runtime's certificate by the sum that the
    // tool was given and refuses another certificate before a request is written, with the
    // specification's text. Wrong behaviour: a tool's connection that ignores the sum, or that
    // reaches only `tcp://` and `unix://` endpoints.
    let runtime = serve("server-cert.pem", &fixtures().join("server-key.pem"));
    let mut client = ControlClient::open(
        &runtime.endpoint(),
        Some("T0K3N"),
        Some(&sum_of("server-cert.pem")),
    )
    .expect("the certificate with the given sum is trusted");
    let response = client
        .send(&json!({"type": "status"}))
        .expect("the status over TLS");
    assert_eq!(response["result"], json!({"state": "running"}));
    drop(client);
    let requests = runtime.requests();
    assert_eq!(requests.len(), 1, "{requests:?}");
    assert_eq!(requests[0]["auth"], "T0K3N");

    let runtime = serve("server-cert.pem", &fixtures().join("server-key.pem"));
    let expected = sum_of("other-host-cert.pem");
    let Err(failed) = ControlClient::open(&runtime.endpoint(), None, Some(&expected)) else {
        panic!("a certificate with another sum is refused");
    };
    assert_eq!(
        failed.to_string(),
        format!(
            "connect control endpoint {}: the runtime's certificate is {}, not the expected {}; \
             check the computer before you trust it",
            runtime.endpoint,
            sum_of("server-cert.pem"),
            expected
        )
    );
    assert!(runtime.requests().is_empty(), "no request reaches it");
}

#[test]
fn a_runtime_on_every_interface_is_trusted_by_the_sum_recorded_for_loopback() {
    // Specification 11, 6.8.0b: a tool given a runtime's endpoint on the unspecified address, such
    // as a runtime's console for its own `tls://0.0.0.0` endpoint, reaches it at loopback and
    // trusts the sum that known runtimes record for the loopback endpoint. Wrong behaviour: the
    // sum looked up for `tls://0.0.0.0:<port>`, so that the self-signed certificate is refused, or
    // a connection to the unspecified address, which Windows refuses.
    let presented = sum_of("server-cert.pem");
    let runtime = serve("server-cert.pem", &fixtures().join("server-key.pem"));
    let port = runtime
        .endpoint
        .rsplit_once(':')
        .map(|(_, port)| port.to_string())
        .expect("the runtime's port");
    let file = known_runtimes(&format!("tls://127.0.0.1:{port} {presented}\n"));
    let mut client = ControlClient::connect_known(
        &ControlEndpoint::Tls(format!("0.0.0.0:{port}")),
        None,
        TIMEOUT,
        Some(&file),
    )
    .expect("the runtime is reached at loopback and trusted by its recorded sum");
    assert_eq!(
        client.pinned_certificate.as_deref(),
        Some(presented.as_str())
    );
    assert_eq!(
        client.request("status", None).expect("status"),
        json!({"state": "running"})
    );
    drop(client);
    assert_eq!(runtime.requests().len(), 1);
}

#[test]
fn a_runtime_on_every_interface_is_trusted_by_the_sum_recorded_for_it_as_given() {
    // Specification 11, 6.8.0b: the sum that known runtimes record for the endpoint as the tool
    // gave it comes first, also for `tls://0.0.0.0:<port>`, which a user may have trusted as such;
    // the loopback endpoint's sum is only the fallback. Wrong behaviour: only the loopback
    // endpoint looked up, so that a runtime trusted by its recorded sum is refused.
    let presented = sum_of("server-cert.pem");
    let runtime = serve("server-cert.pem", &fixtures().join("server-key.pem"));
    let port = runtime
        .endpoint
        .rsplit_once(':')
        .map(|(_, port)| port.to_string())
        .expect("the runtime's port");
    let file = known_runtimes(&format!("tls://0.0.0.0:{port} {presented}\n"));
    let mut client = ControlClient::connect_known(
        &ControlEndpoint::Tls(format!("0.0.0.0:{port}")),
        None,
        TIMEOUT,
        Some(&file),
    )
    .expect("the runtime is trusted by the sum recorded for its endpoint as given");
    assert_eq!(
        client.pinned_certificate.as_deref(),
        Some(presented.as_str())
    );
    assert_eq!(
        client.request("status", None).expect("status"),
        json!({"state": "running"})
    );
    drop(client);
    assert_eq!(runtime.requests().len(), 1);
}

#[test]
fn the_unspecified_address_is_dialled_at_loopback() {
    // Specification 11, 6.8.0b: a runtime that listens on every interface is dialled, and its
    // certificate named, at the loopback address of its family; any other address as it is
    // written. Linux reaches `0.0.0.0` at loopback by itself and Windows refuses it, so the dial's
    // own choice is pinned here on every system. Wrong behaviour: a dial to `0.0.0.0` or `[::]`.
    for (address, dialled) in [
        ("0.0.0.0:9901", "127.0.0.1:9901"),
        ("[::]:9901", "[::1]:9901"),
        ("192.0.2.7:9901", "192.0.2.7:9901"),
        ("[2001:db8::7]:9901", "[2001:db8::7]:9901"),
    ] {
        let (name, socket) =
            crate::tls::dial_target(address).unwrap_or_else(|error| panic!("{address}: {error}"));
        assert_eq!(socket.to_string(), dialled, "{address}");
        assert_eq!(
            name,
            rustls::pki_types::ServerName::from(socket.ip()),
            "{address}"
        );
    }
}
