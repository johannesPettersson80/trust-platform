# Operate OpenOT with SQL Server

Select `sqlserver`, use a dedicated schema/account, and supply the TDS
connection string through the named environment variable. Encryption with CA
verification is mandatory. The table's `tls` sets it:

- `tls = "require"` encrypts TDS 7.4, which every supported SQL Server speaks.
  SQL Server negotiates TLS 1.2 there.
- `tls = "strict"` uses TDS 8.0's strict encryption, which SQL Server 2022 and
  later speak: TLS comes first on the connection and protects everything after
  it, and SQL Server negotiates TLS 1.3 when it allows TLS 1.3, TLS 1.2
  otherwise. Choose it when the server is SQL Server 2022 or later. SQL Server
  on Linux allows the protocols that `network.tlsprotocols` in mssql-conf
  lists; the release gate's server allows `1.2,1.3`.

The connection string's `Encrypt` changes neither. The values that the client
reads, `true`, `false`, `yes` and `no` and `DANGER_PLAINTEXT`, change nothing,
so a server that declines encryption faults persistence. A value that it
cannot read, such as SqlClient's `Strict` or `Mandatory`, faults persistence
before any connection, and the status reads `SQL Server connection URL sets an
Encrypt value that cannot be read - leave Encrypt out and set tls`. A
connection string that sets `TrustServerCertificate=true` or
`TrustServerCertificateCA` faults persistence before any connection, since the
runtime verifies the server's certificate with the CA file that `ca_cert_path`
names; `TrustServerCertificate=false` is accepted. The server's certificate
must name the connection's host name or address among its subject alternative
names, and the server must offer TLS 1.2 with ECDHE and AES-GCM, or TLS 1.3
under `strict` ([TLS](openot-database-persistence.md#tls)). To reach a server
by an address or an alias that its certificate does not name, set
`HostNameInCertificate` in the connection string to a host name that the
certificate names, as Microsoft's SqlClient reads the key: the certificate
must then name that host, and it must still chain to the CA file. SqlClient's
other spelling, `Host Name In Certificate`, is not read.

Use the repository's `examples/openot_database/sqlserver/` example
for native queries, restart, backup, restore, and cleanup. The adapter stores
canonical JSON plus binary-collated identity fields in one transaction with
the checkpoint. It initializes schema generation 1 directly and rejects
incompatible pre-release schemas without changing them.

Monitor sessions, transaction latency, database growth, runtime retries/lag,
and backup jobs. Test CU/major upgrades and recovery on a disposable real SQL
Server before production. Azure SQL is not documented as verified support
until the same candidate passes a real Azure SQL service run.
