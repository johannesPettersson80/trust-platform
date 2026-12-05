### Fixed

- A MySQL or InfluxDB 3 server that refuses the TLS handshake, or whose certificate the runtime
  refuses, and a MySQL server without TLS, now fault OpenOT persistence at once, as PostgreSQL and
  SQL Server servers do. Before, persistence retried them until its retries ran out. A connection
  lost during the handshake is still retried.
- A server certificate that is not yet valid or has expired, a server's `internal_error` TLS alert
  and a TLS message corrupted in the network are retried as a lost connection is, for PostgreSQL,
  TimescaleDB, MySQL and InfluxDB 3: the computer's clock decides the first, and a PLC that sets
  its clock from a time server only after it starts would otherwise fault persistence until a
  restart. SQL Server faults at once on them, as its client reports them as any refused handshake.
- A MySQL CA file that is empty, holds a malformed PEM section or holds a section that is not a
  certificate now faults persistence at once. Before, an empty file left the connection trusting
  only the certificate authorities built into the MySQL client library, and the others were
  retried until a server answered.
- An InfluxDB 3 CA file with a section that is not a certificate now faults persistence, where
  the section was left out without a word.
- A SQL Server `ca_cert_path` whose name does not end in `.pem`, `.crt` or `.der` now stops the
  runtime's start with an error that names the file. Before, the SQL Server client refused the file
  at each connection attempt, and persistence retried it until its retries ran out.
- InfluxDB 3 now trusts every certificate of its `ca_cert_path`, where it took only the first.
