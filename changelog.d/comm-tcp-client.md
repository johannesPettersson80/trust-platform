### Added

- `Comm.TcpClient`, a TCP client for Structured Text programs (specification 49 §4). A program
  connects to a host and a port, sends the bytes of one `ARRAY[*] OF BYTE` and receives into
  another. `ErrorID` and `LastError` say why a connection failed: the peer, the protocol of a
  well-known port such as 102 (S7 communication), and the operating system's error code. The
  runtime runs the connections on a network thread of its own, so a scan never waits for the
  network, and connects again after `RetryTime` when a connection fails.
- `[runtime.sockets]` in `runtime.toml` lists what the program's socket blocks may reach, for
  example `connect = ["10.0.1.7:102", "10.0.1.0/24:502", "plc7.plant.local:48898"]`. A block
  refuses any other address with `NotAllowed`, and names the entry to add (specification 49 §3).
