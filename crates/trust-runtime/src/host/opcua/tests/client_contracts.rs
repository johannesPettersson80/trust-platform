use super::*;
use crate::config::choices::tie_mismatch;

#[cfg(unix)]
static PKI_PATH_SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(unix)]
fn unique_pki_suffix() -> String {
    let sequence = PKI_PATH_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{}-{sequence}-{nanos}", std::process::id())
}

#[test]
fn client_config_rejects_ambiguous_identity_auth_and_access() {
    let cases = [
        (
            "duplicate connection name",
            r#"
[[connections]]
name = "line"
endpoint_url = "opc.tcp://127.0.0.1:4840/a"
[[connections.points]]
var = "first"
node_id = "ns=2;i=1"
type = "bool"

[[connections]]
name = " line "
endpoint_url = "opc.tcp://127.0.0.1:4840/b"
[[connections.points]]
var = "second"
node_id = "ns=2;i=2"
type = "bool"
"#,
        ),
        (
            "endpoint without authority",
            r#"
[[connections]]
name = "line"
endpoint_url = "opc.tcp://"
[[connections.points]]
var = "first"
node_id = "ns=2;i=1"
type = "bool"
"#,
        ),
        (
            "endpoint query without authority",
            r#"
[[connections]]
name = "line"
endpoint_url = "opc.tcp://?query"
[[connections.points]]
var = "first"
node_id = "ns=2;i=1"
type = "bool"
"#,
        ),
        (
            "endpoint fragment without authority",
            r#"
[[connections]]
name = "line"
endpoint_url = "opc.tcp://#fragment"
[[connections.points]]
var = "first"
node_id = "ns=2;i=1"
type = "bool"
"#,
        ),
        (
            "anonymous credentials present",
            r#"
[[connections]]
name = "line"
endpoint_url = "opc.tcp://127.0.0.1:4840"
auth = "anonymous"
username = ""
[[connections.points]]
var = "first"
node_id = "ns=2;i=1"
type = "bool"
"#,
        ),
        (
            "access and writable both present",
            r#"
[[connections]]
name = "line"
endpoint_url = "opc.tcp://127.0.0.1:4840"
[[connections.points]]
var = "first"
node_id = "ns=2;i=1"
type = "bool"
access = "read"
writable = true
"#,
        ),
    ];

    for (case, input) in cases {
        assert!(
            parse_opcua_client_toml(input).is_err(),
            "{case} must fail closed"
        );
    }

    let secret = "sentinel-password-must-not-leak";
    let secret_error = parse_opcua_client_toml(
        format!(
            r#"
[[connections]]
name = "line"
endpoint_url = "opc.tcp://127.0.0.1:4840"
auth = "username"
username = ""
password = "{secret}"
[[connections.points]]
var = "first"
node_id = "ns=2;i=1"
type = "bool"
"#
        )
        .as_str(),
    )
    .expect_err("incomplete username authentication must fail");
    assert!(
        !secret_error.to_string().contains(secret),
        "configuration error exposed the password"
    );
}

#[test]
fn client_config_scalar_type_and_access_aliases_are_stable() {
    for (text, expected) in [
        ("bool", OpcUaDataType::Boolean),
        ("boolean", OpcUaDataType::Boolean),
        ("sint", OpcUaDataType::SByte),
        ("sbyte", OpcUaDataType::SByte),
        ("int8", OpcUaDataType::SByte),
        ("usint", OpcUaDataType::Byte),
        ("byte", OpcUaDataType::Byte),
        ("uint8", OpcUaDataType::Byte),
        ("int", OpcUaDataType::Int16),
        ("int16", OpcUaDataType::Int16),
        ("dint", OpcUaDataType::Int32),
        ("int32", OpcUaDataType::Int32),
        ("lint", OpcUaDataType::Int64),
        ("int64", OpcUaDataType::Int64),
        ("uint", OpcUaDataType::UInt16),
        ("uint16", OpcUaDataType::UInt16),
        ("udint", OpcUaDataType::UInt32),
        ("uint32", OpcUaDataType::UInt32),
        ("ulint", OpcUaDataType::UInt64),
        ("uint64", OpcUaDataType::UInt64),
        ("real", OpcUaDataType::Float),
        ("float", OpcUaDataType::Float),
        ("float32", OpcUaDataType::Float),
        ("lreal", OpcUaDataType::Double),
        ("double", OpcUaDataType::Double),
        ("float64", OpcUaDataType::Double),
        ("string", OpcUaDataType::String),
    ] {
        for candidate in [format!(" {text} "), text.to_ascii_uppercase()] {
            assert_eq!(
                parse_opcua_client_data_type(candidate.as_str()).expect("documented scalar alias"),
                expected,
                "{candidate}"
            );
        }
    }

    for (text, expected) in [
        ("read", OpcUaClientPointAccess::Read),
        ("write", OpcUaClientPointAccess::Write),
        ("read_write", OpcUaClientPointAccess::ReadWrite),
        ("readwrite", OpcUaClientPointAccess::ReadWrite),
        ("read-write", OpcUaClientPointAccess::ReadWrite),
    ] {
        for candidate in [format!(" {text} "), text.to_ascii_uppercase()] {
            assert_eq!(
                parse_opcua_client_access(Some(candidate.as_str()), None)
                    .expect("documented access alias"),
                expected,
                "{candidate}"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn client_pki_operations_do_not_follow_symbolic_links() {
    use std::os::unix::fs::symlink;

    let unique = unique_pki_suffix();
    let root = trust_test_support::unique_temp_path(&format!("trust-opcua-pki-link-root-{unique}"));
    let trusted_external =
        trust_test_support::unique_temp_path(&format!("trust-opcua-pki-link-trusted-{unique}"));
    let rejected_external =
        trust_test_support::unique_temp_path(&format!("trust-opcua-pki-link-rejected-{unique}"));
    std::fs::create_dir_all(root.join("trusted")).expect("trusted root");
    std::fs::create_dir_all(root.join("rejected")).expect("rejected root");
    std::fs::create_dir_all(&trusted_external).expect("external trusted root");
    std::fs::create_dir_all(&rejected_external).expect("external rejected root");
    let trusted_cert = trusted_external.join("outside.der");
    let rejected_cert = rejected_external.join("outside.pem");
    std::fs::write(&trusted_cert, b"trusted outside").expect("external trusted cert");
    std::fs::write(&rejected_cert, b"rejected outside").expect("external rejected cert");
    symlink(&trusted_external, root.join("trusted").join("escape"))
        .expect("trusted directory symlink");
    symlink(&rejected_external, root.join("rejected").join("escape"))
        .expect("rejected directory symlink");

    let listed = list_trusted_certificates_in(&root).expect("list trusted");
    let cleared = clear_trusted_certificates_in(&root).expect("clear trusted");
    let promoted = promote_rejected_certificates_in(&root).expect("promote rejected");
    let trusted_preserved = trusted_cert.is_file();
    let rejected_preserved = rejected_cert.is_file();

    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(trusted_external);
    let _ = std::fs::remove_dir_all(rejected_external);

    assert!(
        listed.is_empty(),
        "trusted listing escaped through a symbolic-link directory"
    );
    assert_eq!(cleared, 0);
    assert_eq!(promoted, 0);
    assert!(trusted_preserved, "clear removed an external certificate");
    assert!(
        rejected_preserved,
        "promotion removed an external rejected certificate"
    );
}

#[cfg(unix)]
#[test]
fn client_pki_root_links_are_not_traversed() {
    use std::os::unix::fs::symlink;

    let unique = unique_pki_suffix();

    let root_link_case =
        trust_test_support::unique_temp_path(&format!("trust-opcua-pki-root-link-{unique}"));
    let external_trusted =
        trust_test_support::unique_temp_path(&format!("trust-opcua-pki-root-external-{unique}"));
    std::fs::create_dir_all(&root_link_case).expect("root-link fixture");
    std::fs::create_dir_all(root_link_case.join("rejected")).expect("rejected fixture");
    std::fs::create_dir_all(&external_trusted).expect("external trusted fixture");
    let external_listed = external_trusted.join("outside.der");
    std::fs::write(&external_listed, b"outside").expect("external listed cert");
    let rejected = root_link_case.join("rejected").join("candidate.der");
    std::fs::write(&rejected, b"candidate").expect("rejected candidate");
    symlink(&external_trusted, root_link_case.join("trusted")).expect("trusted root symlink");

    let listed_via_root_link =
        list_trusted_certificates_in(&root_link_case).expect("list linked trusted root");
    let promotion_via_root_link = promote_rejected_certificates_in(&root_link_case);
    let rejected_preserved = rejected.is_file();
    let external_preserved =
        std::fs::read(&external_listed).expect("external cert after rejected promotion");

    let _ = std::fs::remove_dir_all(&root_link_case);
    let _ = std::fs::remove_dir_all(&external_trusted);

    assert!(
        listed_via_root_link.is_empty(),
        "listing followed a trusted root symbolic link"
    );
    assert!(
        promotion_via_root_link.is_err(),
        "promotion followed a trusted root symbolic link"
    );
    assert!(
        rejected_preserved,
        "failed root-link promotion removed the rejected source"
    );
    assert_eq!(
        external_preserved, b"outside",
        "promotion through a linked root modified an external certificate"
    );
}

#[cfg(unix)]
#[test]
fn client_pki_promotion_target_link_is_rejected() {
    use std::os::unix::fs::symlink;

    let unique = unique_pki_suffix();
    let target_link_case =
        trust_test_support::unique_temp_path(&format!("trust-opcua-pki-target-link-{unique}"));
    let external_target = trust_test_support::unique_temp_path(&format!(
        "trust-opcua-pki-target-external-{unique}.pem"
    ));
    std::fs::create_dir_all(target_link_case.join("trusted")).expect("trusted target root");
    std::fs::create_dir_all(target_link_case.join("rejected")).expect("rejected target root");
    let rejected = target_link_case.join("rejected").join("server.pem");
    std::fs::write(&rejected, b"candidate").expect("rejected candidate");
    std::fs::write(&external_target, b"external original").expect("external target");
    symlink(
        &external_target,
        target_link_case.join("trusted").join("server.pem"),
    )
    .expect("promotion target symlink");

    let promotion = promote_rejected_certificates_in(&target_link_case);
    let external_after = std::fs::read(&external_target).expect("external target after promotion");
    let rejected_after = rejected.exists();

    let _ = std::fs::remove_dir_all(&target_link_case);
    let _ = std::fs::remove_file(&external_target);

    assert!(
        promotion.is_err(),
        "promotion followed an existing destination symbolic link"
    );
    assert_eq!(
        external_after, b"external original",
        "promotion overwrote a file outside the PKI root"
    );
    assert!(
        rejected_after,
        "failed promotion removed the rejected source certificate"
    );
}

#[test]
fn one_shot_service_vectors_require_exact_cardinality() {
    for (operation, expected, actual) in [
        ("read", 2, 1),
        ("read", 1, 2),
        ("write", 3, 2),
        ("write", 2, 3),
    ] {
        let error = validate_opcua_result_cardinality(operation, expected, actual)
            .expect_err("mismatched service vector must fail");
        let detail = error.to_string();
        assert!(
            detail.contains(operation)
                && detail.contains(expected.to_string().as_str())
                && detail.contains(actual.to_string().as_str()),
            "unexpected cardinality diagnostic: {detail}"
        );
    }
    validate_opcua_result_cardinality("read", 2, 2).expect("exact read vector");
    validate_opcua_result_cardinality("write", 2, 2).expect("exact write vector");
}

/// Specification 11, "OPC UA client configuration, trust, and one-shot operation integrity": a
/// connection that fails has the reason in the words of the operating system. Catches the library's
/// `BadNotConnected`, which it gives of each connection that it did not get, whatever the reason,
/// and with which the canvas could not say what happened to a lost server.
#[cfg(feature = "opcua-wire")]
#[test]
fn a_connection_that_fails_names_the_reason() {
    let pki = trust_test_support::unique_temp_path("opcua-no-connection");
    let failure = |port: u16| {
        connect_opcua_client_session(
            &pki,
            &format!("opc.tcp://127.0.0.1:{port}/plant"),
            OpcUaSecurityProfile {
                policy: OpcUaSecurityPolicy::None,
                mode: OpcUaMessageSecurityMode::None,
                allow_anonymous: true,
            },
            &OpcUaClientAuthConfig::Anonymous,
            false,
        )
        .err()
        .expect("no OPC UA server is there")
        .to_string()
    };

    // Linux, macOS and Windows each have a number of their own for a refused connection.
    let nobody = trust_test_support::refused_loopback_port();
    let refused = failure(nobody.port());
    assert!(
        ["(os error 111)", "(os error 61)", "(os error 10061)"]
            .iter()
            .any(|number| refused.contains(number)),
        "{refused}"
    );

    // A server that takes each connection and hangs up at once.
    let hangs_up = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("listen");
    let port = hangs_up.local_addr().expect("its port").port();
    std::thread::spawn(move || hangs_up.incoming().for_each(drop));
    let closed = failure(port);
    assert!(
        closed.contains("the server closed the connection"),
        "{closed}"
    );

    // A server that hangs: its system still takes each connection, and nobody says a word there.
    // The library waits for such a server without an end, so the reason is asked for directly.
    let hangs = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("listen");
    let url = format!(
        "opc.tcp://{}/plant",
        hangs.local_addr().expect("its address")
    );
    let silent = no_connection(&url, ::opcua::types::StatusCode::BadNotConnected).to_string();
    assert!(silent.contains("the server does not answer"), "{silent}");

    assert!(!format!("{refused}{closed}{silent}").contains("BadNotConnected"));
    let _ = std::fs::remove_dir_all(&pki);
}

#[test]
fn client_error_classification_is_stable() {
    let cases = [
        (
            "BadCertificateUntrusted",
            OpcUaClientErrorCode::CertUntrusted,
        ),
        // Whose certificate it is decides who has to act: the user here, or the server's
        // administrator.
        (
            "the server does not accept truST's certificate yet (BadSecurityChecksFailed)",
            OpcUaClientErrorCode::ClientCertRefused,
        ),
        (
            "BadIdentityTokenRejected",
            OpcUaClientErrorCode::AuthRequired,
        ),
        (
            "no matching OPC UA endpoint for basic256sha256 / sign",
            OpcUaClientErrorCode::UnsupportedSecurityProfile,
        ),
        (
            "connection refused",
            OpcUaClientErrorCode::EndpointUnreachable,
        ),
    ];
    for (message, expected) in cases {
        let error = RuntimeError::ControlError(message.to_string().into());
        assert_eq!(classify_opcua_client_error(&error), expected, "{message}");
    }

    for message in ["BadUserAccessDenied", "BadNotReadable", "BadNodeIdUnknown"] {
        let error = RuntimeError::ControlError(message.to_string().into());
        assert_eq!(
            classify_opcua_client_browse_error(&error),
            OpcUaClientErrorCode::BrowseDenied,
            "{message}"
        );
    }
}

/// The client file's one connection with `connection`, lines of its table, and one point with
/// `point`, lines of the point's table, as the runtime reads it.
fn read_connection(
    connection: &str,
    point: &str,
) -> Result<OpcUaClientConnectionConfig, RuntimeError> {
    parse_opcua_client_toml(&format!(
        "[[connections]]\nname = \"line\"\nendpoint_url = \"opc.tcp://127.0.0.1:4840\"\n{connection}\n\
         [[connections.points]]\nvar = \"first\"\nnode_id = \"ns=2;i=1\"\n{point}\n"
    ))
    .map(|mut config| config.connections.remove(0))
}

/// Each value that the hover of a connection's `auth` and of a point's `type` and `access` lists is
/// one that the runtime takes when it reads the file, as written and in capitals with spaces around
/// it; it refuses a value of none of them, and a point that only writes. A match on each
/// enumeration fails to compile when a value is added, so that the hover lists it too. Wrong
/// behaviour caught: a hover that offers `write`, which the runtime refuses, or that leaves out a
/// type that the runtime takes.
#[test]
fn each_value_that_a_hover_lists_is_one_that_the_file_takes() {
    let _ = |data_type: OpcUaDataType| match data_type {
        OpcUaDataType::Boolean
        | OpcUaDataType::SByte
        | OpcUaDataType::Byte
        | OpcUaDataType::Int16
        | OpcUaDataType::Int32
        | OpcUaDataType::Int64
        | OpcUaDataType::UInt16
        | OpcUaDataType::UInt32
        | OpcUaDataType::UInt64
        | OpcUaDataType::Float
        | OpcUaDataType::Double
        | OpcUaDataType::String => (),
    };
    let _ = |access: OpcUaClientPointAccess| match access {
        OpcUaClientPointAccess::Read
        | OpcUaClientPointAccess::Write
        | OpcUaClientPointAccess::ReadWrite => (),
    };
    let user = OpcUaClientAuthConfig::UserName {
        username: SmolStr::default(),
        password: SmolStr::default(),
    };
    let logins = [
        std::mem::discriminant(&OpcUaClientAuthConfig::Anonymous),
        std::mem::discriminant(&user),
    ];
    let types = [
        OpcUaDataType::Boolean,
        OpcUaDataType::SByte,
        OpcUaDataType::Int16,
        OpcUaDataType::Int32,
        OpcUaDataType::Int64,
        OpcUaDataType::Byte,
        OpcUaDataType::UInt16,
        OpcUaDataType::UInt32,
        OpcUaDataType::UInt64,
        OpcUaDataType::Float,
        OpcUaDataType::Double,
        OpcUaDataType::String,
    ];
    let accesses = [
        OpcUaClientPointAccess::Read,
        OpcUaClientPointAccess::ReadWrite,
    ];
    let forms: [fn(&str) -> String; 2] = [str::to_owned, |text| {
        format!(" {} ", text.to_ascii_uppercase())
    }];
    for written in forms {
        // `username` needs a user name and a password, which `anonymous` refuses.
        let auth = |text: &str| {
            let auth = format!("auth = \"{}\"", written(text));
            read_connection(
                &format!("{auth}\nusername = \"op\"\npassword = \"pw\""),
                "type = \"bool\"",
            )
            .or_else(|_| read_connection(&auth, "type = \"bool\""))
            .map(|connection| std::mem::discriminant(&connection.auth))
        };
        assert_eq!(tie_mismatch(&client_values::AUTH, auth, &logins), None);
        let data_type = |text: &str| {
            read_connection("", &format!("type = \"{}\"", written(text)))
                .map(|connection| connection.points[0].data_type)
        };
        assert_eq!(
            tie_mismatch(&client_values::POINT_TYPE, data_type, &types),
            None
        );
        let access = |text: &str| {
            read_connection(
                "",
                &format!("type = \"bool\"\naccess = \"{}\"", written(text)),
            )
            .map(|connection| connection.points[0].access)
        };
        assert_eq!(
            tie_mismatch(&client_values::POINT_ACCESS, access, &accesses),
            None
        );
        assert!(read_connection(
            "",
            &format!("type = \"bool\"\naccess = \"{}\"", written("write"))
        )
        .is_err());
    }
}

/// Specification 11, "OPC UA client configuration, trust, and one-shot operation integrity": the
/// client's certificate store is `security/opcua/client-connections` in the folder of the project's
/// runtime files, which is the project folder, or the store folder for a runtime on a program
/// store's `current` link; `TRUST_RUNTIME_OPCUA_CLIENT_PKI_DIR` names another folder for every
/// operation; an operation without a project uses `trust-runtime-opcua-client` in the temporary
/// folder. Catches the temporary folder for a project, which a restart may empty, a store in the
/// bundle that `current` names, which a deployment leaves behind, and a project's store that
/// ignores the variable.
#[test]
fn the_client_store_is_kept_with_the_projects_runtime_files() {
    let root = trust_test_support::unique_temp_path(&format!(
        "trust-opcua-client-store-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let project = root.join("project");
    std::fs::create_dir_all(&project).expect("project folder");
    let in_folder = |folder: &std::path::Path| {
        folder
            .join("security")
            .join("opcua")
            .join("client-connections")
    };

    assert_eq!(client_pki_dir(None, Some(&project)), in_folder(&project));
    assert_eq!(
        client_pki_dir(Some("/configured/pki".into()), Some(&project)),
        std::path::PathBuf::from("/configured/pki")
    );
    assert_eq!(
        client_pki_dir(None, None),
        // temp-root-ok: the product's own store without a project; the test makes nothing there.
        std::env::temp_dir().join("trust-runtime-opcua-client")
    );

    #[cfg(unix)]
    {
        let store = root.join("store");
        std::fs::create_dir_all(store.join("bundles").join("b1")).expect("a bundle");
        std::os::unix::fs::symlink(
            std::path::Path::new("bundles").join("b1"),
            store.join("current"),
        )
        .expect("the current link");
        assert_eq!(
            client_pki_dir(None, Some(&store.join("current"))),
            in_folder(&store)
        );
    }
}

/// Specification 11, OPC UA client configuration: a store whose certificate an earlier truST made
/// under the name of one of its client's operations keeps that identity, so that the client presents
/// the name and the URI that the certificate names, and keeps the certificate; a new store gets
/// the client's one identity in a key pair of its own; a certificate that names a known name with
/// another URI, which truST never made, is no earlier identity. Wrong behaviour caught: the client's
/// one URI presented with an earlier certificate, which a server refuses as
/// `Bad_CertificateUriInvalid` (Codex on #1220), a new key pair made over the store's own, and an
/// identity taken from a certificate's name alone.
#[cfg(feature = "opcua-wire")]
#[test]
fn a_store_that_an_earlier_client_made_keeps_its_identity() {
    let root = trust_test_support::unique_temp_path("trust-opcua-client-identity");
    let made = |folder: &str, name: &str, uri: &str| {
        let store = root.join(folder);
        ::opcua::crypto::CertificateStore::new(&store)
            .create_and_store_application_instance_cert(
                &::opcua::crypto::X509Data {
                    key_size: 2048,
                    common_name: name.to_owned(),
                    organization: name.to_owned(),
                    organizational_unit: name.to_owned(),
                    country: "IE".to_owned(),
                    state: "Dublin".to_owned(),
                    alt_host_names: vec![uri.to_owned(), "localhost".to_owned()],
                    certificate_duration_days: 365,
                },
                false,
            )
            .expect("a store's key pair");
        store
    };
    let own = |store: &std::path::Path| {
        std::fs::read(store.join("own").join("cert.der")).expect("the store's certificate")
    };
    let presented = |store: &std::path::Path| {
        let description = build_opcua_client(store, false)
            .expect("the client")
            .application_description();
        (
            description.application_name.text.as_ref().to_owned(),
            description.application_uri.as_ref().to_owned(),
        )
    };

    for (index, (name, uri)) in [
        (
            "truST OPC UA runtime client",
            "urn:trust:runtime:opcua:persistent-client",
        ),
        ("truST OPC UA discovery", "urn:trust:runtime:opcua:discover"),
        ("truST OPC UA test", "urn:trust:runtime:opcua:test"),
        ("truST OPC UA browse", "urn:trust:runtime:opcua:browse"),
    ]
    .into_iter()
    .enumerate()
    {
        let store = made(&format!("earlier-{index}"), name, uri);
        let certificate = own(&store);
        assert_eq!(
            presented(&store),
            (name.to_owned(), uri.to_owned()),
            "{name}"
        );
        assert_eq!(own(&store), certificate, "{name}: a new key pair");
    }

    let new = root.join("new");
    assert_eq!(
        presented(&new),
        (
            "truST OPC UA client".to_owned(),
            OPCUA_CLIENT_APPLICATION_URI.to_owned()
        )
    );
    let made_by_the_client = ::opcua::crypto::CertificateStore::new(&new)
        .read_own_cert_and_pkey()
        .expect("the client's key pair")
        .0;
    assert_eq!(
        made_by_the_client.is_application_uri_valid(OPCUA_CLIENT_APPLICATION_URI),
        ::opcua::types::StatusCode::Good
    );

    let foreign = made("foreign", "truST OPC UA test", "urn:example:plant-client");
    assert_eq!(
        presented(&foreign),
        (
            "truST OPC UA client".to_owned(),
            OPCUA_CLIENT_APPLICATION_URI.to_owned()
        )
    );
    std::fs::remove_dir_all(&root).ok();
}
