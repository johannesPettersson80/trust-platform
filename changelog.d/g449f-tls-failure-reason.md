### Changed

- The OpenOT persistence status now says why the TLS of a PostgreSQL, TimescaleDB, MySQL or
  InfluxDB 3 connection failed, such as `PostgreSQL TLS certificate is a CA certificate` or
  `MySQL TLS certificate issuer not trusted`. Before, it named only the step, such as
  `MySQL connect with required TLS`, so an operator could not tell which certificate rule the
  server broke.
