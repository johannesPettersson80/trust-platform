//! The EtherNet/IP driver against specification 50: `enip.toml`, how a global lies over a tag's
//! bytes, the session and the tag services against a simulated controller, the cyclic exchange
//! and the messages of the block. Each expected value is worked out by hand from the
//! specification, and each test names the wrong behaviour it would catch.

mod config;
mod cyclic;
mod layout;
mod message;
mod tags;
