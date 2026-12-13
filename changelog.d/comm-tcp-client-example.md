### Added

- The example `examples/communication/tcp_client` teaches `Comm.TcpClient` step by step: a weighing
  station asks its scale for the weight, collects each reply from the stream of bytes, loses the
  scale and finds it again, while `ErrorID`, `LastError`, the link's alarm and `ctl events` say what
  happened. It runs with `trust-runtime` alone, as a second program plays the scale with a
  `Comm.TcpServer` (specification 49 §12).
