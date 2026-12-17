### Added

- `Comm.UdpSocket` exchanges UDP datagrams between a program and the hosts on its network
  (specification 49 §6). The block opens a socket on a local address and port, which
  `[runtime.sockets] listen` allows unless the port is 0, and sends the first `TxLength` bytes of
  `TxBuffer` as one datagram to a host and port that `connect` allows. Each datagram that arrives is
  written whole into `RxBuffer`, one per write, with the address and port it came from in
  `FromHost` and `FromPort`, and `Truncated` says when it was cut. A socket with `LocalPort` 0 takes
  only datagrams from hosts and ports that `connect` allows, and counts the others as dropped.
  A send to the sender of a datagram that the socket took needs no entry of `connect`, as a TCP
  server answers its client, so a UDP server answers clients whose ports the network chose; the
  socket keeps its newest 64 senders until it closes.
  A send above 65,507 bytes fails with the new cause `DatagramTooLarge`. The runtime opens and
  keeps the socket on its network thread and opens it again after `RetryTime`, so a scan never
  waits for the network.
- A `UdpSocket` is a link named `udp:<instance path>` like the TCP blocks, with the same fault
  tracing (specification 49 §8, §9): `LastError` names the cause and the entry to add, `ctl events`
  records the socket's opening and closing and each datagram that `LocalPort` 0 dropped,
  `ctl traffic` lists each datagram with the address and port it came from or went to, `--pcapng`
  takes the datagrams as UDP packets with right checksums, `ctl diagnose` tests its route and gives
  the cause, and the link's `Detail` and counters, with the datagrams dropped, show in Devices &
  Connections as a `UDP socket` of role `PEER`.
- A cycle trace keeps what the runtime wrote into a `UdpSocket` as it does for a `TcpClient`: the
  bytes of each datagram, cut to `RxBuffer`, by the variable the buffer names, and the outputs that
  changed, `FromHost` and `FromPort` among them. `trust-dev replay` writes them back in the same
  cycles, so the program gets the same datagrams in the same scans, and its sends go nowhere.
- The Comm library guide has a chapter on `UdpSocket`, and the example project
  `examples/communication/udp_socket` teaches it with a tank that asks a simulated level
  transmitter for its level.
