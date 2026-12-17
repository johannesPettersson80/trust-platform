### Added

- `trust-runtime ctl diagnose <link>` tests a socket block's link step by step and names the
  cause in one sentence, such as `Nothing listens on port 102 (S7 communication) of 10.0.1.7: the
  host refused the test connection in 1 ms.` For a client it gives the addresses a host name
  resolves to, the `[runtime.sockets]` entry that allows each, or the entry to add, the route
  from this computer, a test connection to the port, closed at once, and the block's own
  connection with its counters; for a server, its `listen` entry, its port and its client. It makes
  no test connection to an address the lists do not allow, nor beside the block's open
  connection, and it ends with 1 when a step failed. The control request is `comm.diagnose`
  (Engineer; specification 49 §8 item 4).
