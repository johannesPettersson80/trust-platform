### Fixed

- OPC UA server: when another program takes the server's port while the runtime starts, the error
  gives the operating system's reason, such as `Address already in use (os error 98)`, as it does
  when the port was taken before, instead of the server library's internal form
  `Os { code: 98, kind: AddrInUse, ... }`.
