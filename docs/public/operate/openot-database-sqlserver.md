# Operate OpenOT with SQL Server

Select `sqlserver`, use a dedicated schema/account, and supply the TDS
connection string through the named environment variable. Encryption with CA
verification is mandatory, whatever the connection string's `Encrypt` says. A
connection string that sets `TrustServerCertificate=true` or
`TrustServerCertificateCA` faults persistence before any connection, since the
runtime verifies the server's certificate with the CA file that `ca_cert_path`
names; `TrustServerCertificate=false` is accepted. The server's certificate
must name the connection's host name or address among its subject alternative
names, and the server must offer TLS 1.2 with ECDHE and AES-GCM
([TLS](openot-database-persistence.md#tls)).

Use the repository's `examples/openot_database/sqlserver/` example
for native queries, restart, backup, restore, and cleanup. The adapter stores
canonical JSON plus binary-collated identity fields in one transaction with
the checkpoint. It initializes schema generation 1 directly and rejects
incompatible pre-release schemas without changing them.

Monitor sessions, transaction latency, database growth, runtime retries/lag,
and backup jobs. Test CU/major upgrades and recovery on a disposable real SQL
Server before production. Azure SQL is not documented as verified support
until the same candidate passes a real Azure SQL service run.
