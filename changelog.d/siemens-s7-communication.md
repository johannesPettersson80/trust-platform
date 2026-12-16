### Added

- The runtime talks to Siemens S7-300, S7-400, S7-1200 and S7-1500 CPUs with S7 communication
  (PUT/GET over port 102), with no add-on product. `[runtime.s7]` in `runtime.toml` switches the
  driver on, and `s7.toml` names each CPU, with its rack and slot or its TSAPs, and the points to
  exchange: the program's global, the address (`DB10.DBD4`, `M10.3`, `IW2`, `QB0`), the IEC type
  and whether the runtime reads or writes it. Values reach the program before its scan and leave
  after it, on a thread of each connection, so the scan never waits for the network. A
  global named `<var>_quality` of the new type `Comm.S7Quality` tells `Stale`, `Good` or `Error`.
  Each CPU is a link `s7:<name>` that `Comm.Link` reads with its state and a summary, `Comm.S7Error`
  names 25 causes, such as the CPU not permitting PUT/GET or a data
  block with optimized access, each with what to check, and the event store records `s7` events
  (connected, closed, failed, point_failed, request_failed), throttled so that a CPU that refuses
  all night leaves a few dozen. The blocks `Comm.S7Get` and `Comm.S7Put` read and write an address
  range on demand, as Siemens's `GET` and `PUT` do, with `Busy`, `Done`, `Error` and `ErrorID`
  like the socket blocks. The addresses to reach are those of `[runtime.sockets] connect`. A new crate,
  `trust-s7`, holds the protocol's bytes without `std`, for the computer runtime and the chips'
  firmware alike (specification 51).
