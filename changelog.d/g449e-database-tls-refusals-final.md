### Fixed

- A MySQL or InfluxDB 3 server that refuses the TLS handshake or whose certificate is refused, a MySQL server
  without TLS, a MySQL or InfluxDB 3 CA file that is empty or holds something other than certificates, and a
  SQL Server `ca_cert_path` without a `.pem`, `.crt` or `.der` name now fault OpenOT persistence at once, or
  stop the start, instead of retrying until the retries ran out. An empty MySQL CA file trusted the client
  library's built-in authorities.
- A certificate not yet valid or expired, an `internal_error` alert and a corrupted TLS message are retried as
  a lost connection is for PostgreSQL, TimescaleDB, MySQL and InfluxDB 3, since a PLC may set its clock only
  after it starts.
- InfluxDB 3 trusts every certificate of its `ca_cert_path`, where it took only the first.
