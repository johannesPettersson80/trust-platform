### Fixed

- A SQL Server connection string with `TrustServerCertificate=true` now faults OpenOT persistence
  before any connection, and the status says that the URL trusts any certificate. Before, the
  setting stopped the persistence worker without a fault, so persistence stood still while its
  status stayed as it was.
- A SQL Server connection string with `TrustServerCertificateCA` now faults persistence before any
  connection. Before, the CA file it named was trusted beside `ca_cert_path`.
- A persistence worker that stops on an internal error now faults OpenOT persistence, with an
  error that points to the runtime's standard error. Before, its status stayed as it was.
