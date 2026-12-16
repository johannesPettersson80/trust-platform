### Added

- The runtime keeps a history of each `Comm.TcpClient` connection in its event store, which
  `trust-runtime ctl events` prints (specification 49 §8 item 2): a `socket` event when a
  connection opens, with how many attempts failed and how long the link was down before it; when it
  ends, with its cause, how long it was open and the bytes each way; and when an attempt fails, with
  the address that a host's name resolved to. A connection that keeps failing records each kind at
  most once a minute, then less and less often, with how many it counted, so it never crowds the
  faults out of the store.
