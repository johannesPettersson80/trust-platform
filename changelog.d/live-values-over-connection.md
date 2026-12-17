### Changed

- Live Values reads, writes, forces and releases the runtime the controller bar is connected to without
  a debug session, with the token Connect used; the runtime's role decides what is allowed, and a
  runtime that keeps debugging disabled shows its values too.
