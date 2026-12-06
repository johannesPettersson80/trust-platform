### Added

- OpenOT persistence to SQL Server takes `tls = "strict"` in `[runtime.openot.persistence.sqlserver]`,
  TDS 8.0's strict encryption for SQL Server 2022 and later: TLS comes first on the connection,
  SQL Server negotiates TLS 1.3 there when the server allows it, and the connection offers the
  hybrid post-quantum key exchange X25519MLKEM768 first. `tls = "require"`, encrypted TDS 7.4 over TLS 1.2, stays as it was
  (specification 33).

### Changed

- A SQL Server connection URL whose `Encrypt` the client cannot read, such as SqlClient's `Strict`
  or `Mandatory`, is still refused before any connection, now with a message that names `tls`,
  which sets the encryption, in place of one about a feature of the client library. The persistence
  status shows its summary, where it showed only "SQL Server parse connection string".
