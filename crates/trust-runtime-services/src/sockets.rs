//! A program's TCP socket blocks on a device that has its own network (specification 49 §10 item
//! 2), and the control requests of the blocks (§8), answered alike on every runtime: the traffic
//! each block keeps (`comm.traffic`), and a block's link tested step by step (`comm.diagnose`).

pub mod blocks;
pub mod diagnose;
pub mod traffic;
