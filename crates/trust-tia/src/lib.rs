//! Siemens target inputs and preview, independent of the host compiler (specification 53).

#![forbid(unsafe_code)]

mod application;

pub use application::{Application, Area, Binding, Instance, Task, Version};
