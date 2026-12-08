### Changed

- The browser IDE's runtime decides what an address typed in the connection dialog names (`POST /api/probe`),
  takes an address without `http://`, and refuses one with a path, query or user-info with a hint.

### Fixed

- The browser IDE of an HTTPS runtime connects to it, a Recent entry that serves HTTPS reconnects over HTTPS,
  and the port field works for an IPv6 address in brackets.
