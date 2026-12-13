### Added

- `Comm.TcpServer`, a TCP server for Structured Text programs (specification 49 §5). A program
  listens on a local port that `[runtime.sockets] listen` allows and serves the device or computer
  that connects, such as a barcode scanner or a camera, sending and receiving as `Comm.TcpClient`
  does. Several blocks on one port serve as many clients, each new client going to the first block
  without one; a client that finds every block busy is closed at once and recorded as
  `turned_away`. `ClientHost` and `ClientPort` give the client, and `ErrorID` says why a port
  cannot listen: `PortInUse`, `PortDenied` or `NotAllowed`.
