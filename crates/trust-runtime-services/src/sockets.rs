//! The control requests of a program's TCP and UDP blocks (specification 49 §8), answered alike
//! on every runtime: the traffic each block keeps (`comm.traffic`), and a block's link tested
//! step by step (`comm.diagnose`).

pub mod diagnose;
pub mod traffic;
