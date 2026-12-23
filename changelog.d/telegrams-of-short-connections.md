### Fixed

- **TCP telegrams on short connections.** Once `Comm.TcpServer` sees a client close, the next
  client waits until the program has the last bytes of the previous telegram.
  The runtime keeps up to 64 KiB of unread data, so if more bytes are waiting it cannot see
  the end yet and may turn the next client away. A `Comm.TcpClient` also waits for the program
  to take the last bytes before reconnecting.
- **Full TCP receive buffer.** The block now detects a disconnect at exactly 64 KiB and drops
  a full queue if it reports `NoBuffer`, so the next connection can go ahead.
- **Changes to `listen`.** Removing a port stops new connections but keeps a client already
  accepted and waiting for a free block.
- The TCP link shows how many bytes are waiting for the program, for example
  `120 B of the last connection wait for the program`.
