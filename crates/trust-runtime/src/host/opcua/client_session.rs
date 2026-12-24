//! The sessions of the OPC UA client (specification 11, "OPC UA client configuration, trust, and
//! one-shot operation integrity"): the one identity and certificate that it shows, and the steps in
//! which a session opens. The steps are taken one by one, because a server may refuse the client in
//! one of them and mean something else in the next.

use std::io::{self, Read as _};
use std::net::{TcpStream, ToSocketAddrs as _};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use ::opcua::client::prelude::{
    Client, ClientBuilder, EndpointDescription, IdentityToken, MessageSecurityMode, Session,
    SessionService as _,
};
use ::opcua::core::comms::url::hostname_port_from_url;
use ::opcua::core::constants::DEFAULT_OPC_UA_SERVER_PORT;
use ::opcua::crypto::{CertificateStore, SecurityPolicy, X509};
use ::opcua::sync::RwLock;
use ::opcua::types::StatusCode;
use base64::Engine as _;
use serde::Serialize;

use super::{
    opcua_status_error, promote_rejected_certificates_in, to_wire_security_mode,
    to_wire_security_policy, OpcUaClientAuthConfig, OpcUaSecurityProfile,
    CLIENT_CERTIFICATE_REFUSED, OPCUA_CLIENT_APPLICATION_URI, SERVER_CERTIFICATE_UNTRUSTED,
};
use crate::error::RuntimeError;

/// The client's application name, the same in every session and discovery.
const OPCUA_CLIENT_APPLICATION_NAME: &str = "truST OPC UA client";

/// The client's own certificate, which a server has to accept before it lets the client in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OpcUaClientCertificate {
    /// The name that the server's list of certificates shows.
    pub name: String,
    /// The thumbprint (OPC UA Part 6 §6.2.2, SHA-1) that the list shows beside it.
    pub thumbprint: String,
    /// Its DER bytes in base64, for a server that takes a file.
    pub der: String,
}

/// The client's own certificate in the store `pki_dir`, none before its first use.
#[must_use]
pub fn own_client_certificate(pki_dir: &Path) -> Option<OpcUaClientCertificate> {
    let der = std::fs::read(CertificateStore::new(pki_dir).own_certificate_path()).ok()?;
    let certificate = X509::from_der(&der).ok()?;
    Some(OpcUaClientCertificate {
        name: certificate.common_name().ok()?,
        thumbprint: certificate.thumbprint().as_hex_string(),
        der: base64::engine::general_purpose::STANDARD.encode(&der),
    })
}

/// Writes a `.gitignore` of `*` into the client's certificate store `pki_dir` when it has none, so
/// that version control never takes the client's private key from a project folder
/// (specification 11). A store that the client cannot write gets no `.gitignore`, and no key pair
/// from the client either.
fn keep_out_of_version_control(pki_dir: &Path) {
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(pki_dir.join(".gitignore"))
    {
        let _ = std::io::Write::write_all(&mut file, b"*\n");
    }
}

/// The application names and URIs with which an earlier truST made the client's key pair, one for
/// each of its operations (until checklist G624): the runtime client's, the discovery's, the
/// test's and the browse's.
const EARLIER_CLIENT_IDENTITIES: [(&str, &str); 4] = [
    (
        "truST OPC UA runtime client",
        "urn:trust:runtime:opcua:persistent-client",
    ),
    ("truST OPC UA discovery", "urn:trust:runtime:opcua:discover"),
    ("truST OPC UA test", "urn:trust:runtime:opcua:test"),
    ("truST OPC UA browse", "urn:trust:runtime:opcua:browse"),
];

/// The application name and URI that the client presents with its certificate store `pki_dir`:
/// those of [`EARLIER_CLIENT_IDENTITIES`] that the store's certificate names, by its common name
/// and its first subject alternative name, where an earlier truST made it, as a store that
/// `TRUST_RUNTIME_OPCUA_CLIENT_PKI_DIR` names may hold, so that a server that trusts the
/// certificate and checks its URI keeps accepting the client (OPC UA Part 4 §5.6.2); else the
/// client's one name and URI (specification 11).
fn client_identity(pki_dir: &Path) -> (&'static str, &'static str) {
    let (certificate, _) = CertificateStore::new(pki_dir).read_own_cert_and_pkey_optional();
    certificate
        .and_then(|certificate| {
            let name = certificate.common_name().ok()?;
            EARLIER_CLIENT_IDENTITIES
                .into_iter()
                .find(|(earlier, uri)| {
                    *earlier == name
                        && certificate.is_application_uri_valid(uri) == StatusCode::Good
                })
        })
        .unwrap_or((OPCUA_CLIENT_APPLICATION_NAME, OPCUA_CLIENT_APPLICATION_URI))
}

/// The OPC UA client, as the one application that every session and discovery presents, with its
/// certificate store `pki_dir`, which gets its key pair at its first use, and its `.gitignore`;
/// a store that an earlier truST made keeps the identity of its certificate ([`client_identity`]).
/// The client accepts exactly the server certificates that the store trusts, whatever name and
/// dates they carry: the user accepted that very certificate, by its sum.
pub(super) fn build_opcua_client(
    pki_dir: &Path,
    trust_server_certificate: bool,
) -> Result<Client, RuntimeError> {
    std::fs::create_dir_all(pki_dir).map_err(|err| {
        RuntimeError::ControlError(format!("create OPC UA client PKI: {err}").into())
    })?;
    keep_out_of_version_control(pki_dir);
    let (application_name, application_uri) = client_identity(pki_dir);
    ClientBuilder::new()
        .application_name(application_name)
        .application_uri(application_uri)
        .product_uri("urn:trust:runtime")
        .pki_dir(pki_dir)
        .create_sample_keypair(true)
        .trust_server_certs(trust_server_certificate)
        .verify_server_certs(false)
        // The session never reconnects by itself: a client connection's worker reconnects it with a
        // new session (specification 11), and a one-shot operation connects once either way.
        .session_retry_limit(0)
        .client()
        .ok_or_else(|| RuntimeError::ControlError("failed to build OPC UA client".into()))
}

pub(super) fn connect_opcua_client_session(
    pki_dir: &Path,
    endpoint_url: &str,
    security: OpcUaSecurityProfile,
    auth: &OpcUaClientAuthConfig,
    trust_server_certificate: bool,
) -> Result<Arc<RwLock<Session>>, RuntimeError> {
    if trust_server_certificate {
        // The opcua crate treats an already-rejected certificate as stronger than the
        // auto-trust flag. The canvas "Trust certificate" action is explicit user consent,
        // so promote rejected certificates before retrying the secure connection.
        promote_rejected_certificates_in(pki_dir)?;
    }
    let mut client = build_opcua_client(pki_dir, trust_server_certificate)?;
    let endpoints = client
        .get_server_endpoints_from_url(endpoint_url)
        .map_err(|status| no_connection(endpoint_url, status))?;
    let endpoint = Client::find_matching_endpoint(
        endpoints.as_slice(),
        endpoint_url,
        to_wire_security_policy(security.policy),
        to_wire_security_mode(security.mode),
    )
    .ok_or_else(|| {
        RuntimeError::ControlError(
            format!(
                "no matching OPC UA endpoint for {} / {}",
                security.policy.as_config_value(),
                security.mode.as_config_value()
            )
            .into(),
        )
    })?;
    let token = match auth {
        OpcUaClientAuthConfig::Anonymous => IdentityToken::Anonymous,
        OpcUaClientAuthConfig::UserName { username, password } => {
            IdentityToken::UserName(username.to_string(), password.to_string())
        }
    };
    open(pki_dir, &mut client, endpoint, token)
}

/// How long the client waits for the server's port when it asks why it got no connection.
const OPENS_WITHIN: Duration = Duration::from_secs(3);

/// How soon a server that takes no client closes the port that it opened.
const HANGS_UP_WITHIN: Duration = Duration::from_secs(1);

/// Why the server at `endpoint_url` told nothing. The crate says `BadNotConnected` of every
/// connection that it did not get, whatever the reason, so the client then tries the port itself
/// and has the words of the operating system (specification 11).
pub(super) fn no_connection(endpoint_url: &str, status: StatusCode) -> RuntimeError {
    if status != StatusCode::BadNotConnected {
        return opcua_status_error(status);
    }
    let reason = try_port(endpoint_url).map_or_else(|error| error.to_string(), str::to_owned);
    RuntimeError::ControlError(format!("no connection to the OPC UA server: {reason}").into())
}

/// Opens the port of `endpoint_url`, as the crate does, and tells what the server does there.
fn try_port(endpoint_url: &str) -> io::Result<&'static str> {
    let (host, port) = hostname_port_from_url(endpoint_url, DEFAULT_OPC_UA_SERVER_PORT)
        .map_err(|status| io::Error::new(io::ErrorKind::InvalidInput, status.to_string()))?;
    let address = format!("{host}:{port}")
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such host"))?;
    let mut port = TcpStream::connect_timeout(&address, OPENS_WITHIN)?;
    port.set_read_timeout(Some(HANGS_UP_WITHIN))?;
    let hung_up = match port.read(&mut [0]) {
        Ok(read) => read == 0,
        Err(error) => !matches!(
            error.kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
        ),
    };
    Ok(if hung_up {
        "the server closed the connection"
    } else {
        "the server does not answer"
    })
}

/// Opens a session: the secure channel, in which the client shows its certificate, the session, in
/// which the server shows its own, and the login (OPC UA Part 4 §5.5 and §5.6).
fn open(
    pki_dir: &Path,
    client: &mut Client,
    endpoint: EndpointDescription,
    token: IdentityToken,
) -> Result<Arc<RwLock<Session>>, RuntimeError> {
    let secured = endpoint.security_mode != MessageSecurityMode::None;
    let session = client
        .new_session_from_info((endpoint.clone(), token))
        .map_err(|error| RuntimeError::ControlError(error.into()))?;
    {
        let opening = session.write();
        opening.connect_no_retry().map_err(|status| {
            // The server gave its endpoints a moment ago. When it now hangs up on the client's
            // certificate, the crate does not say so: it waits until the time for the answer is
            // over.
            let hung_up = matches!(
                status,
                StatusCode::BadTimeout | StatusCode::BadConnectionClosed
            );
            if secured && (hung_up || is_about_a_certificate(status)) {
                certificate_error(CLIENT_CERTIFICATE_REFUSED, status)
            } else {
                opcua_status_error(status)
            }
        })?;
        opening.create_session().map_err(|status| {
            if !secured || !is_about_a_certificate(status) {
                return opcua_status_error(status);
            }
            // The crate checks the server's certificate in this step too, so the refusal is the
            // server's only when that one is trusted.
            certificate_error(
                if trusts(pki_dir, &endpoint) {
                    CLIENT_CERTIFICATE_REFUSED
                } else {
                    SERVER_CERTIFICATE_UNTRUSTED
                },
                status,
            )
        })?;
        opening.activate_session().map_err(opcua_status_error)?;
    }
    Ok(session)
}

/// One of the two does not accept the other's certificate: `what` says which one.
fn certificate_error(what: &str, status: StatusCode) -> RuntimeError {
    RuntimeError::ControlError(format!("{what} ({status})").into())
}

/// A server that refuses a certificate often says no more than `BadSecurityChecksFailed`, so that
/// it helps no attacker (OPC UA Part 4 §6.1.3).
fn is_about_a_certificate(status: StatusCode) -> bool {
    status == StatusCode::BadSecurityChecksFailed
        || status.to_string().starts_with("BadCertificate")
}

/// Whether the store `pki_dir` trusts the certificate of `endpoint`, and its key suits the
/// endpoint's security.
fn trusts(pki_dir: &Path, endpoint: &EndpointDescription) -> bool {
    let Ok(certificate) = X509::from_byte_string(&endpoint.server_certificate) else {
        return false;
    };
    let policy = SecurityPolicy::from_uri(endpoint.security_policy_uri.as_ref());
    let suits = certificate
        .key_length()
        .is_ok_and(|length| policy.is_valid_keylength(length));
    let store = CertificateStore::new(pki_dir);
    let name = CertificateStore::cert_file_name(&certificate);
    suits
        && store.trusted_certs_dir().join(&name).exists()
        && !store.rejected_certs_dir().join(&name).exists()
}
