### Security

- PostgreSQL, TimescaleDB and SQL Server connections, the search's probe of MQTT brokers and the
  language server's connection to a simulator now use rustls, as truST's other TLS connections do,
  and offer the hybrid post-quantum key exchange X25519MLKEM768 first on every system. Before, they
  used each system's own TLS library, OpenSSL on Linux, Schannel on Windows and Secure Transport on
  macOS, so what they offered depended on the system. SQL Server still negotiates classical ECDHE,
  since it speaks TLS 1.3 only with the strict encryption of TDS 8.0. PostgreSQL keeps binding SCRAM
  authentication to the server's certificate.

### Changed

- A PostgreSQL, TimescaleDB or SQL Server server now needs TLS 1.2 or 1.3 with ECDHE and AES-GCM or
  ChaCha20-Poly1305, and a certificate that names the connection's host name or address among its
  subject alternative names; a name in the common name alone no longer counts. Every certificate
  of `ca_cert_path` is trusted, where PostgreSQL took only the first.
