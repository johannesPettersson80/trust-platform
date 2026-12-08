### Fixed

- A SQL Server connection string with `TrustServerCertificate=true` or `TrustServerCertificateCA` faults
  OpenOT persistence before any connection; the first stopped the worker silently, and the second's CA was
  trusted beside `ca_cert_path`. A worker that stops on an internal error faults persistence too.
