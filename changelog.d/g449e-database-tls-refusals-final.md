### Fixed

- A MySQL or InfluxDB 3 server that refuses the TLS handshake, or whose certificate the runtime
  refuses, and a MySQL server without TLS, now fault OpenOT persistence at once, as PostgreSQL and
  SQL Server servers do. Before, persistence retried them until its retries ran out. A connection
  lost during the handshake is still retried.
- A MySQL CA file that is empty or holds a malformed PEM section now faults persistence at once.
  Before, an empty file left the connection trusting only the certificate authorities built into
  the MySQL client library, and a malformed one was retried.
- A SQL Server `ca_cert_path` whose name does not end in `.pem`, `.crt` or `.der` now stops the
  runtime's start with an error that names the file. Before, the SQL Server client refused the file
  at each connection attempt, and persistence retried it until its retries ran out.
- InfluxDB 3 now trusts every certificate of its `ca_cert_path`, where it took only the first.
