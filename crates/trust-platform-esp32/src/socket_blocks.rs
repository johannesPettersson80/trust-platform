//! The sockets a program's socket blocks take from the C6's network when it loads (specification 49
//! §10 item 2; specification 34 MEM-12 and Appendix D.2): one socket for each block, a `UdpSocket`
//! too, and one more for a program with a `TcpServer`, at most the chip file's number, and the
//! memory the blocks' traffic may take, which the load checks against the memory left. A socket
//! keeps its protocol from the load, so the pool is made of TCP sockets and UDP sockets; when the
//! blocks need more than the chip file gives, the TCP blocks take theirs first, then the UDP
//! sockets, and the `TcpServer`'s spare socket comes last.

use trust_platform_net::Pool;
use trust_runtime_services::sockets::blocks::{BlockCount, DeviceBlocks};

use crate::profile::{BLOCK_SOCKETS, BLOCK_TRAFFIC};

/// What a program's blocks take at its load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SocketClaim {
    /// The sockets of the program's pool, of each protocol.
    pub pool: Pool,
    /// The bytes the blocks' traffic and waiting pieces may take beyond the sockets' own buffers.
    pub traffic_bytes: usize,
}

/// The claim of a program with `count` blocks; none for a program without blocks, which takes no
/// socket.
#[must_use]
pub fn plan(count: BlockCount) -> Option<SocketClaim> {
    (count.blocks > 0).then(|| {
        let tcp_blocks = (count.blocks - count.udp).min(BLOCK_SOCKETS);
        let udp = count.udp.min(BLOCK_SOCKETS - tcp_blocks);
        let spare = usize::from(count.serves).min(BLOCK_SOCKETS - tcp_blocks - udp);
        SocketClaim {
            pool: Pool {
                tcp: tcp_blocks + spare,
                udp,
            },
            traffic_bytes: DeviceBlocks::traffic_bytes(count.blocks, BLOCK_TRAFFIC),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn count(blocks: usize, udp: usize, serves: bool) -> BlockCount {
        BlockCount {
            blocks,
            udp,
            serves,
        }
    }

    fn pool(count: BlockCount) -> Option<Pool> {
        plan(count).map(|claim| claim.pool)
    }

    #[test]
    fn a_program_without_blocks_takes_no_socket() {
        // Specification 49 §10 item 2: a program without the blocks takes none.
        assert_eq!(plan(count(0, 0, false)), None);
    }

    #[test]
    fn each_block_takes_a_socket_of_its_protocol_and_a_server_one_more() {
        // §10 item 2: one socket for each block, and one more for a program with a `TcpServer`; a
        // `UdpSocket` takes a UDP socket, and the server's spare is a TCP socket. Catches a pool of
        // one protocol only, which would give a `UdpSocket` a TCP socket's place or the other way.
        assert_eq!(pool(count(1, 0, false)), Some(Pool { tcp: 1, udp: 0 }));
        assert_eq!(pool(count(2, 0, false)), Some(Pool { tcp: 2, udp: 0 }));
        assert_eq!(pool(count(2, 0, true)), Some(Pool { tcp: 3, udp: 0 }));
        assert_eq!(pool(count(1, 1, false)), Some(Pool { tcp: 0, udp: 1 }));
        assert_eq!(pool(count(2, 1, false)), Some(Pool { tcp: 1, udp: 1 }));
        assert_eq!(pool(count(3, 1, true)), Some(Pool { tcp: 3, udp: 1 }));
    }

    #[test]
    fn the_pool_stops_at_the_chip_files_four_sockets() {
        // Appendix H.4: the C6 has 4; the blocks beyond them report `NoFreeSocket`.
        assert_eq!(pool(count(4, 0, true)), Some(Pool { tcp: 4, udp: 0 }));
        assert_eq!(pool(count(9, 0, false)), Some(Pool { tcp: 4, udp: 0 }));
    }

    #[test]
    fn when_the_blocks_need_more_the_tcp_blocks_take_theirs_first_then_udp_then_the_spare() {
        // Appendix D.2: with 3 TCP blocks, a `UdpSocket`, a `TcpServer` among them and 4 sockets,
        // the three TCP blocks take 3 and the `UdpSocket` the fourth, so the server has no spare.
        // Catches a pool that gives the spare before a block its socket, which would leave the
        // `UdpSocket` with `NoFreeSocket` for a socket that only turns a client away.
        assert_eq!(pool(count(4, 1, true)), Some(Pool { tcp: 3, udp: 1 }));
        // Five blocks of which two are UDP: three TCP take 3, one UDP the fourth.
        assert_eq!(pool(count(5, 2, false)), Some(Pool { tcp: 3, udp: 1 }));
        // Only UDP blocks beyond the file: four sockets, none for a spare.
        assert_eq!(pool(count(6, 6, false)), Some(Pool { tcp: 0, udp: 4 }));
    }

    #[test]
    fn the_traffic_of_each_block_takes_4096_bytes() {
        // Appendix D.2: 2 x (512 + 8 x 192) = 4,096 bytes for a block; two blocks 8,192, a
        // `UdpSocket` among them too.
        assert_eq!(
            plan(count(1, 0, false)).map(|claim| claim.traffic_bytes),
            Some(4_096)
        );
        assert_eq!(
            plan(count(2, 1, true)).map(|claim| claim.traffic_bytes),
            Some(8_192)
        );
    }
}
