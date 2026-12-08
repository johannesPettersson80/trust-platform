### Added

- OpenOT persistence to SQL Server takes `tls = "strict"` in `[runtime.openot.persistence.sqlserver]`, TDS
  8.0's strict encryption for SQL Server 2022 and later: TLS 1.3 where the server allows it, offering
  X25519MLKEM768 first. `tls = "require"` stays as it was.

### Changed

- A SQL Server URL whose `Encrypt` the client cannot read, such as `Strict`, is refused with a message that
  names `tls`, which the status shows.
