//! The simulation facts a status answer reports about the target and its speed (specification 35, A2.4 and B9.2; specification 46,
//! §6.1). Every runtime computes them with the rules of `trust_runtime_services::simulation`. The status answer carries the speed
//! words, the runtime's HMI display shows the same speed from the same facts (it translates only the phrase for a speed that is
//! behind), and the engine names the target from them.

#[cfg(test)]
#[path = "speed_tests.rs"]
mod tests;

pub use trust_runtime_services::simulation::{speed_facts, SpeedFacts};
