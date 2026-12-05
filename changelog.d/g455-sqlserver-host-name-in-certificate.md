### Added

- The SQL Server guide and specification 33 document the connection string's
  `HostNameInCertificate`, which names the host that the server's certificate must name in place
  of the connection's host, for a server reached by an address or an alias that its certificate
  does not name. The certificate must still chain to the CA file that `ca_cert_path` names.
