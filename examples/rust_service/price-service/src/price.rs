//! The electricity price, and the heater's setpoint for it.

use std::sync::Arc;
use std::time::Duration;

/// Below this price, in EUR/MWh, electricity is cheap and the heater stores heat.
pub const CHEAP_BELOW: f64 = 50.0;

/// The setpoint while electricity is cheap, in °C: the tank stores heat for later.
pub const STORE: f32 = 65.0;

/// The setpoint while it is not, in °C.
pub const NORMAL: f32 = 50.0;

/// How long a fetch waits for the source's answer.
const TIMEOUT: Duration = Duration::from_secs(2);

/// The heater's setpoint at `price` EUR/MWh.
#[must_use]
pub fn setpoint_for(price: f64) -> f32 {
    if price < CHEAP_BELOW {
        STORE
    } else {
        NORMAL
    }
}

/// The price in a source's answer, `{"price": 38.2, "unit": "EUR/MWh"}`.
///
/// # Errors
///
/// An answer that is no JSON object with a number `price`.
pub fn parse(body: &str) -> Result<f64, String> {
    let answer: serde_json::Value =
        serde_json::from_str(body).map_err(|error| format!("the answer is no JSON: {error}"))?;
    answer
        .get("price")
        .and_then(serde_json::Value::as_f64)
        .ok_or_else(|| format!("the answer has no number \"price\": {body}"))
}

/// Fetches the price from `url`. An `https` source gets TLS from rustls with the aws-lc-rs
/// provider, which offers the hybrid post-quantum key exchange X25519MLKEM768 first, as truST's own
/// connections do, so that an answer recorded today cannot be read later with a quantum computer.
///
/// # Errors
///
/// A source that does not answer within 2 s, answers with an error, or gives no price.
pub fn fetch(url: &str) -> Result<f64, String> {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .tls_config(tls)
        .build()
        .into();
    let body = agent
        .get(url)
        .call()
        .map_err(|error| error.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|error| error.to_string())?;
    parse(&body)
}

#[cfg(test)]
mod tests;
