### Added

- `trust-runtime ctl traffic <link> --pcapng [<file>]` saves the traffic that a `Comm.TcpClient`
  or `Comm.TcpServer` keeps as a pcapng file for Wireshark (specification 49 §8 item 3). The
  runtime rebuilds each piece as the TCP segments between the two ends of its connection, numbered
  by the bytes each way, so that Wireshark reassembles the stream and decodes the protocol in it;
  a connection's opening, close, reset and refused attempt become their packets, with each event
  as a comment, an attempt to a host named by its name at the address the name resolved to. `comm.traffic` with `"format": "pcapng"` takes the capture, whose file a client
  reads in parts with their CRC-32 and the file's SHA-256, as it reads a cycle trace.
