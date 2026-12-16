### Added

- The ESP32-C6 runs a program's `Comm.TcpClient` and `Comm.TcpServer` blocks over its Wi-Fi
  network (specification 49 §10 item 2). The chip has four sockets for the blocks, each with 2 KiB
  buffers each way, and each block keeps its newest 512 bytes of traffic in at most 8 pieces, which
  `comm.traffic` reads. The load takes one socket for each block and one more for a program with a
  `TcpServer`, and refuses a program whose blocks leave too little memory, with the numbers. A block
  that finds no free socket reports `NoFreeSocket` and tries again after `RetryTime`; a router's
  unreachable report gives `Unreachable`; a name resolves through the chip's name servers. The rules
  are those of a computer's blocks: the `[runtime.sockets]` lists, the error texts, the events, the
  counters and the keep-alive.
- A `Comm.UdpSocket` does not run on a chip yet: the load counts it among the blocks, and the block
  fails with `Other` and the text `open a socket on <where it receives>: this device does not run
  UDP sockets yet`, so that no block of a program stays silent.
- The STM32U5A9 has no network, so its chip file gives it no socket, and an enabled block there
  reports `NoNetwork`.
- A chip file gives its sockets in `[sockets]`: how many the network has for the blocks, and the
  bytes and pieces of traffic each block keeps (specification 34 Appendix H).

### Changed

- The deployment record has version 5, which carries the `[runtime.sockets]` lists to a chip
  (specification 34 §5.1.1). Records of versions 1 to 4 load as before, with no lists.
