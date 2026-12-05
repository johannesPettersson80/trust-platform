//! The tests of `price.rs`: the setpoint rule, the source's answer and the fetch's key exchange.

use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use rustls::NamedGroup;

use super::{fetch, parse, setpoint_for, NORMAL, STORE};

#[test]
fn a_price_below_fifty_stores_heat_and_fifty_or_more_does_not() {
    // The README's rule: below 50 EUR/MWh the setpoint is 65 °C, at 50 and above 50 °C.
    // Catches a rule that takes 50 itself as cheap, or that swaps the two setpoints.
    assert_eq!(setpoint_for(38.2), STORE);
    assert_eq!(setpoint_for(49.9), STORE);
    assert_eq!(setpoint_for(50.0), NORMAL);
    assert_eq!(setpoint_for(120.0), NORMAL);
    assert_eq!((STORE, NORMAL), (65.0, 50.0));
}

#[test]
fn the_price_is_the_number_of_the_answers_price() {
    // The stand-in's answer, a whole number, and answers without a price. Catches a parser
    // that takes another field, or that gives a price for an answer without one.
    assert_eq!(parse(r#"{"price": 38.2, "unit": "EUR/MWh"}"#), Ok(38.2));
    assert_eq!(parse(r#"{"price": 120}"#), Ok(120.0));
    assert!(parse(r#"{"unit": "EUR/MWh"}"#).is_err());
    assert!(parse(r#"{"price": "cheap"}"#).is_err());
    assert!(parse("Service Unavailable").is_err());
}

#[test]
fn an_https_fetch_offers_the_hybrid_post_quantum_key_exchange_first() {
    // A source that reads the ClientHello that opens the fetch's TLS handshake, then closes.
    // The fetch offers the hybrid post-quantum X25519MLKEM768 first, then X25519, secp256r1
    // and secp384r1. Catches a fetch on ureq's default provider, ring, which offers the last
    // three only.
    let listener = TcpListener::bind("127.0.0.1:0").expect("the source's listener");
    let address = listener.local_addr().expect("the source's address");
    let source = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("the fetch's connection");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("the source's wait");
        let mut acceptor = rustls::server::Acceptor::default();
        loop {
            match acceptor.read_tls(&mut stream) {
                Ok(0) => return Err(ErrorKind::UnexpectedEof.to_string()),
                Ok(_) => {}
                Err(error) => return Err(error.to_string()),
            }
            match acceptor.accept() {
                Ok(Some(accepted)) => {
                    let hello = accepted.client_hello();
                    return Ok(hello.named_groups().unwrap_or_default().to_vec());
                }
                Ok(None) => {}
                Err((error, _)) => return Err(error.to_string()),
            }
        }
    });
    assert!(fetch(&format!("https://{address}/price")).is_err());
    // A fetch that never connected leaves the source waiting: this connection ends its wait.
    let _ = TcpStream::connect(address);
    let offered = source.join().expect("the source's thread");
    assert_eq!(
        offered,
        Ok(vec![
            NamedGroup::X25519MLKEM768,
            NamedGroup::X25519,
            NamedGroup::secp256r1,
            NamedGroup::secp384r1,
        ])
    );
}
