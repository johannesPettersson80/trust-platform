### Security

- PostgreSQL, TimescaleDB and SQL Server connections, the search's probe of MQTT brokers and the language
  server's connection to a simulator use rustls, as truST's other TLS connections do, and offer the hybrid
  post-quantum key exchange X25519MLKEM768 first on every system; they used each system's own TLS library. SQL
  Server still negotiates classical ECDHE.
- A PostgreSQL or TimescaleDB connection requires TLS whatever the URL's `sslmode` says, and `sslmode=disable`
  is refused. With the default `sslmode`, a server, or anyone between, that answered it had no TLS got the
  login in plain text.

### Changed

- PostgreSQL, TimescaleDB and SQL Server servers need TLS 1.2 or 1.3 with ECDHE and AES-GCM or
  ChaCha20-Poly1305, and an X.509 v3 certificate that names the host among its subject alternative names; a
  name in the common name alone no longer counts, and a `CA:TRUE` certificate, such as a self-signed one from
  `openssl req -x509`, is refused as the server's. The OpenOT database persistence guide shows how to make a
  CA and a server certificate. Every certificate of `ca_cert_path` is trusted, where PostgreSQL took only the
  first.
