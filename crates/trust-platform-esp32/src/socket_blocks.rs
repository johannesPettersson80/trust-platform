//! The sockets a program's socket blocks take from the C6's network when it loads (specification 49
//! §10 item 2; specification 34 MEM-12 and Appendix D.2): one socket for each block, a `UdpSocket`
//! too, and one more for a program with a `TcpServer`, at most the chip file's number, and the
//! memory the blocks' traffic may take, which the load checks against the memory left.

use trust_runtime_services::sockets::blocks::{BlockCount, DeviceBlocks};

use crate::profile::{BLOCK_SOCKETS, BLOCK_TRAFFIC};

/// What a program's blocks take at its load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SocketClaim {
    /// The sockets of the program's pool.
    pub pool: usize,
    /// The bytes the blocks' traffic and waiting pieces may take beyond the sockets' own buffers.
    pub traffic_bytes: usize,
}

/// The claim of a program with `count` blocks; none for a program without blocks, which takes no
/// socket.
#[must_use]
pub fn plan(count: BlockCount) -> Option<SocketClaim> {
    (count.blocks > 0).then(|| SocketClaim {
        pool: (count.blocks + usize::from(count.serves)).min(BLOCK_SOCKETS),
        traffic_bytes: DeviceBlocks::traffic_bytes(count.blocks, BLOCK_TRAFFIC),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn count(blocks: usize, serves: bool) -> BlockCount {
        BlockCount { blocks, serves }
    }

    #[test]
    fn a_program_without_blocks_takes_no_socket() {
        // Specification 49 §10 item 2: a program without the blocks takes none.
        assert_eq!(plan(count(0, false)), None);
    }

    #[test]
    fn each_block_takes_a_socket_and_a_server_one_more() {
        // §10 item 2: one socket for each block, and one more for a program with a `TcpServer`.
        assert_eq!(plan(count(1, false)).map(|claim| claim.pool), Some(1));
        assert_eq!(plan(count(2, false)).map(|claim| claim.pool), Some(2));
        assert_eq!(plan(count(2, true)).map(|claim| claim.pool), Some(3));
    }

    #[test]
    fn the_pool_stops_at_the_chip_files_four_sockets() {
        // Appendix H.4: the C6 has 4; the blocks beyond them report `NoFreeSocket`.
        assert_eq!(plan(count(4, true)).map(|claim| claim.pool), Some(4));
        assert_eq!(plan(count(9, false)).map(|claim| claim.pool), Some(4));
    }

    #[test]
    fn the_traffic_of_each_block_takes_4096_bytes() {
        // Appendix D.2: 2 x (512 + 8 x 192) = 4,096 bytes for a block; two blocks 8,192.
        assert_eq!(
            plan(count(1, false)).map(|claim| claim.traffic_bytes),
            Some(4_096)
        );
        assert_eq!(
            plan(count(2, true)).map(|claim| claim.traffic_bytes),
            Some(8_192)
        );
    }
}
