### Added

- The ESP32-C6 runs a program's `Comm.UdpSocket` over its Wi-Fi network (specification 49 §6 and §10
  item 2). The socket takes one of the chip's four sockets for blocks with 2 KiB buffers each way,
  opens on `LocalHost` and `LocalPort` (a port from 49,152 up for `LocalPort` 0), sends the first
  `TxLength` bytes as one datagram of at most 1,472 bytes and writes each datagram that arrives into
  `RxBuffer`, with the address it came from. A longer send fails with `Other` and `send to
  <host>:<port>: Message too long`; the chip keeps at most 8 datagrams or 2 KiB that the program has
  not taken, and a datagram that finds no room is lost, as UDP loses datagrams. A router's
  unreachable report about a datagram changes nothing. The rules, the lists, the events, the
  counters, the traffic and the control requests are those of a computer's blocks.
- `trust-runtime ctl diagnose` tests a socket block's link on a chip as on a computer, with the same
  steps and words (specification 49 §8 item 4). The chip takes the steps between its scans, so no
  scan waits for a diagnosis, and answers when they end, up to the 3 minutes `ctl diagnose` waits;
  until then it reads no other request, and a second diagnosis runs alone afterwards. The test
  connection comes from a socket that the network keeps for it, never overlaps a client's own
  attempt, and is not made while the client's own connection is open.
