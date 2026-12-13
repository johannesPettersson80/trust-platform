### Added

- Devices & Connections shows each `Comm.TcpClient` and `Comm.TcpServer` of a running program as a
  connection of its runtime (specification 25 §5.13, specification 11 §6.8.1a): a `TCP client` or
  `TCP server` with its address, its state (`Connecting`, `Connected`, `Error`, `Disabled`), the
  link's `Detail`, such as `10.0.0.5:44818, attempt 37, next in 4 s`, and its link's name and
  `LastError` in the inspector. A block in error is a fault in the issues list. Once the program
  stops, its blocks stay listed as `Stopped`, so that a block whose communication failed can still
  be found. `fleet.topology` lists the blocks as `tcp` clients and `tcp_server` services.

### Fixed

- A connection's tile in Devices & Connections is titled with its protocol's product name as the
  language server words it, so a Rust service's tile reads `Rust service`, not `service`.
