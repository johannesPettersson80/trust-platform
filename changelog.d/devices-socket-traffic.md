### Added

- Devices & Connections shows the traffic of a `Comm.TcpClient` or `Comm.TcpServer`: its
  inspector's `Traffic` lists the pieces that the block's runtime keeps, oldest first, each with
  its time in UTC, `in` or `out`, its length and its bytes in hexadecimal and as text, and the
  connection's events in their place (specification 25 §5.13, specification 49 §8 item 3).
  `Refresh` reads the list again, and `Save capture…` saves the block's traffic as a pcapng file
  for Wireshark, written by the language server from the runtime's capture. While the language
  server's trace logs message parameters, the traffic, which may hold a protocol's passwords, is
  not read.
