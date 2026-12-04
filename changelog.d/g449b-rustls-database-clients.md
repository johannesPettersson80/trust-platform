### Security

- PostgreSQL, TimescaleDB and SQL Server connections, the search's probe of MQTT brokers and the
  language server's connection to a simulator now use rustls, as truST's other TLS connections do,
  and offer the hybrid post-quantum key exchange X25519MLKEM768 first on every system. Before, they
  used each system's own TLS library, OpenSSL on Linux, Schannel on Windows and Secure Transport on
  macOS, so what they offered depended on the system. SQL Server still negotiates classical ECDHE,
  since it speaks TLS 1.3 only with the strict encryption of TDS 8.0. PostgreSQL keeps binding SCRAM
  authentication to the server's certificate when the certificate is signed with RSA or ECDSA and
  SHA-256 or SHA-384, or with RSA and SHA-512.
- A PostgreSQL or TimescaleDB connection now requires TLS whatever its connection URL's `sslmode`
  says, as `tls = "require"` states, so a server without TLS is refused. Before, with the URL's
  default `sslmode`, a server that answered that it has no TLS, or anyone between the runtime and the
  server who answered so, got the login in plain text. A URL with `sslmode=disable` is now refused.

### Changed

- A PostgreSQL, TimescaleDB or SQL Server server now needs TLS 1.2 or 1.3 with ECDHE and AES-GCM or
  ChaCha20-Poly1305, and an X.509 version 3 certificate of a server that names the connection's host
  name or address among its subject alternative names. A name in the common name alone no longer
  counts, and a certificate whose basic constraints say `CA:TRUE`, such as a self-signed one made
  with `openssl req -x509`, is refused as the server's certificate. The OpenOT database persistence
  guide shows how to make a certificate authority and a server certificate. Every certificate of
  `ca_cert_path` is trusted, where PostgreSQL took only the first.
