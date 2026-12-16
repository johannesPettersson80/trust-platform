//! The blocks' network and connections as the device's services drive them
//! (`trust_runtime_services::sockets::blocks`): the services own the rules and the traits, and
//! this crate gives them its sockets.

use alloc::boxed::Box;
use alloc::vec::Vec;

use trust_runtime_core::sockets::client::Carried;
use trust_runtime_core::sockets::link::{Happened, Last, Timing};
use trust_runtime_core::sockets::SocketAllowList;
use trust_runtime_services::sockets::blocks::{BlockConnection, BlockNetwork};

use super::{BlockLink, BlockSockets};

impl BlockConnection for BlockLink {
    fn connect(&mut self, host: &str, port: u16, timing: Timing) {
        BlockLink::connect(self, host, port, timing);
    }

    fn listen(&mut self, local_host: &str, port: u16, timing: Timing) {
        BlockLink::listen(self, local_host, port, timing);
    }

    fn set_timing(&mut self, timing: Timing) {
        BlockLink::set_timing(self, timing);
    }

    fn close(&mut self) -> Last {
        BlockLink::close(self)
    }

    fn send(&mut self, id: u32, bytes: Vec<u8>) {
        BlockLink::send(self, id, bytes);
    }

    fn carried(&self) -> Carried {
        BlockLink::carried(self)
    }

    fn take_happened(&mut self) -> Vec<Happened> {
        BlockLink::take_happened(self)
    }

    fn receive(&mut self, limit: usize, deliver: &mut dyn FnMut(&[u8]) -> bool) -> usize {
        BlockLink::receive(self, limit, deliver)
    }
}

impl BlockNetwork for BlockSockets {
    fn connection(&mut self, timing: Timing) -> Box<dyn BlockConnection> {
        Box::new(self.link(timing))
    }

    fn set_allow(&mut self, allow: &SocketAllowList) {
        BlockSockets::set_allow(self, allow.clone());
    }

    fn utc_us(&self) -> u64 {
        BlockSockets::utc_us(self)
    }

    fn set_scan(&mut self, scan: u64) {
        self.set_cycle(scan);
    }
}
