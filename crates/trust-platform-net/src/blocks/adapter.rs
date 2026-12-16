//! The blocks' network and connections as the device's services drive them
//! (`trust_runtime_services::sockets::blocks`): the services own the rules and the traits, and
//! this crate gives them its sockets.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::net::SocketAddrV4;

use trust_runtime_core::sockets::cause::Failure;
use trust_runtime_core::sockets::client::{BlockKind, Carried};
use trust_runtime_core::sockets::link::{Happened, Last, Timing};
use trust_runtime_core::sockets::SocketAllowList;
use trust_runtime_services::sockets::blocks::{Answer, BlockConnection, BlockNetwork, Question};

use super::{BlockLink, BlockSockets, UdpBlockLink};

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

    fn take_turn(&mut self) -> bool {
        BlockLink::take_turn(self)
    }

    fn give_turn(&mut self) {
        BlockLink::give_turn(self);
    }

    fn opened_since(&self) -> Option<(SocketAddrV4, u64)> {
        BlockLink::opened_since(self)
    }

    fn next_attempt_us(&self) -> Option<u64> {
        BlockLink::next_attempt_us(self)
    }
}

impl BlockConnection for UdpBlockLink {
    fn open(&mut self, local_host: &str, port: u16, timing: Timing) -> Result<(), Failure> {
        UdpBlockLink::open(self, local_host, port, timing);
        Ok(())
    }

    fn set_timing(&mut self, timing: Timing) {
        UdpBlockLink::set_timing(self, timing);
    }

    fn close(&mut self) -> Last {
        UdpBlockLink::close(self)
    }

    fn carried(&self) -> Carried {
        UdpBlockLink::carried(self)
    }

    fn take_happened(&mut self) -> Vec<Happened> {
        UdpBlockLink::take_happened(self)
    }

    fn send_to(&mut self, id: u32, bytes: Vec<u8>, host: String, port: u16) {
        UdpBlockLink::send_to(self, id, bytes, host, port);
    }

    fn receive_datagram(&mut self, deliver: &mut dyn FnMut(SocketAddrV4, &[u8]) -> bool) -> bool {
        UdpBlockLink::receive_datagram(self, deliver)
    }

    fn next_attempt_us(&self) -> Option<u64> {
        UdpBlockLink::next_attempt_us(self)
    }
}

impl BlockNetwork for BlockSockets {
    fn connection(&mut self, kind: BlockKind, timing: Timing) -> Box<dyn BlockConnection> {
        match kind {
            BlockKind::TcpClient | BlockKind::TcpServer => Box::new(self.link(timing)),
            BlockKind::UdpSocket => Box::new(self.udp_link(timing)),
        }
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

    fn ask(&mut self, question: Question) {
        BlockSockets::ask(self, question);
    }

    fn answer(&mut self) -> Option<Answer> {
        BlockSockets::answer(self)
    }
}
