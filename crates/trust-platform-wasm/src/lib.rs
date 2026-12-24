//! The truST runtime as a WebAssembly module (specification 44 §8.10; specification 34 Appendix
//! D.6): the shared resource loop, its services and the kernel, with the chip platform whose ports
//! call the host. Any host that supplies the host interface of specification 44 NX-19 runs it, and
//! this crate holds no code of any one host.
//!
//! The functions of the interface, every import and every export, are in `abi` alone, the crate's
//! only unsafe code. The rest:
//! - [`components`]: the components of the runtime that the module holds;
//! - [`interface`]: what the interface's numbers mean;
//! - [`drivers`]: the drivers of a record that the host's process image takes the place of;
//! - [`flash`]: a flash's rules, which the instance keeps over the host's plain storage;
//! - [`placement`]: where a program's module lies in the instance's memory, after the core's checks
//!   of the module (`trust_runtime_core::native::wasm_module`);
//! - `ports`: the clock, the wait, the watchdog, the control link and the process image;
//! - `storage`: the program and checkpoint slots and the sectors of the settings and pairings;
//! - `code`: a program's module, bound by the host;
//! - `loader`: the loader of compiled programs;
//! - `runtime`: the instance, which the exports drive.
//!
//! Only `components`, `drivers`, `flash`, `interface` and `placement` build for any other target, for
//! their tests.
#![warn(missing_docs)]

pub mod components;
pub mod drivers;
pub mod flash;
pub mod interface;
pub mod placement;

#[cfg(target_arch = "wasm32")]
#[allow(unsafe_code)]
mod abi;
#[cfg(target_arch = "wasm32")]
mod code;
#[cfg(target_arch = "wasm32")]
mod loader;
#[cfg(target_arch = "wasm32")]
mod ports;
#[cfg(target_arch = "wasm32")]
mod runtime;
#[cfg(target_arch = "wasm32")]
mod storage;
