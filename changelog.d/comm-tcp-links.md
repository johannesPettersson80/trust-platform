### Added

- `Comm.Link` shows each `Comm.TcpClient` of the program as the link `tcp:<instance path>`, like
  any other link (specification 49 §9): its state, `LastError`, counters and alarm, and a `Detail`
  that sums it up, such as `10.0.0.5:44818, open 2 h 13 min, 1.2 MB in, 380 kB out` or
  `10.0.0.5:44818, attempt 37, next in 4 s`. A link whose block an online change removed reads
  `Unknown`.
