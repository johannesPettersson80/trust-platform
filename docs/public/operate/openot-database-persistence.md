# OpenOT database persistence

OpenOT persistence stores the semantic records produced by the truST runtime as
canonical OpenOT documents. It is intended for alarms, messages, values, state
changes, batch and recipe history, operator/security actions, electronic
signatures, explicit loss ranges, and unresolved placeholders. It is not a
replacement for the periodic historian: use `[runtime.observability]` when the
requirement is regular time-series sampling rather than event/audit semantics.

Persistence is disabled by default. The database is selected only in TOML:

```toml
[runtime.openot.persistence]
enabled = true
backend = "sqlite"

[runtime.openot.persistence.sqlite]
path = "history/trust-logging.sqlite3"
```

Supported selectors are `sqlite`, `postgresql`, `timescaledb`, `mysql`,
`sqlserver`, and `influxdb3`. MariaDB uses the `mysql` selector and adapter but
is verified as a separate database product. Azure SQL is not claimed as
verified support until the real Azure service matrix passes.

## Choose a database

| Product | A good fit when | Operational boundary |
|---|---|---|
| SQLite | one runtime needs a local, zero-service audit store | protect and back up the database file and parent directory |
| PostgreSQL | several clients need transactional SQL and mature operations | run and monitor a TLS-enabled server |
| TimescaleDB | PostgreSQL semantics plus time-range operations are required | install and retain the TimescaleDB extension; plain PostgreSQL is not equivalent |
| MySQL | the site already operates MySQL 8.4 LTS | use the reviewed TLS/collation/schema settings |
| MariaDB | the site standard is MariaDB 11.8 LTS | select `mysql`, but follow MariaDB-specific backup and upgrade procedures |
| SQL Server | Microsoft SQL Server is the managed plant database | use encrypted TDS and a dedicated schema/account |
| InfluxDB 3 | event data must also be queried through InfluxDB SQL | the local SQLite spool is the durability authority during HTTP outages |

There is no universal best backend. SQLite is the easiest first deployment.
Choose a network database when existing operations, multi-client access,
retention tooling, or centralized backup outweigh the extra service and TLS
work.

## Delivery and failure behavior

The PLC scan writes only to the bounded OpenOT shared-memory ring. A supervised
host worker reads the ring, accounts for loss, resolves each record with the
generated `openot-definition.json`, and commits documents outside the scan
thread. A database outage does not stop PLC execution.

Generated event evaluation still consumes scan time. The canonical example is
a coverage stress workload and is intentionally not a cycle-time baseline.
Benchmark the exact production attribute set and ring capacity on the target;
the fact that database I/O is off-scan does not make authoring instrumentation
free.

Release qualification on the reviewed warm x86_64 runner requires each listed
product to exceed 100 canonical documents/second sustained capacity, 250
documents/second burst catch-up, and 500 ms p95 commit latency for the
37-document conformance batch. These floors compare release candidates; they
do not replace capacity testing with the real network, storage, retention,
backup load, and authored event volume of a plant deployment.

For SQL backends, a document batch and its absolute ring cursor commit in one
transaction. A failed transaction advances neither. Retrying the same canonical
document identity and content is idempotent; the same identity with different
content fails closed. If the producer outruns the bounded ring, the database
contains an explicit loss document rather than invented values.

InfluxDB 3 first commits canonical documents and the checkpoint to its local
SQLite spool using WAL and full synchronous durability, then delivers them to
InfluxDB in order. During an HTTP/server outage, inspect spool pressure and
restore connectivity before its bounded storage is exhausted. Locally durable
spool entries are reported as `remote_pending`; the service cannot report
`ready` until that counter returns to zero.
If the configured InfluxDB endpoint is unreachable during initial startup, the
PLC runtime continues and persistence reports `retrying` under the configured
bounded reconnect policy. A reached endpoint that rejects authentication or
authorization is a permanent configuration/credential failure and reports
`faulted` instead of consuming that retry budget.
`max_bytes` bounds the spool's logical SQLite page footprint. A full spool
rolls back the incoming documents and checkpoint together and faults visibly;
allow additional filesystem headroom for WAL and allocation overhead.

The runtime `status` response exposes `openot_persistence` with state, selected
backend, the shared `schema_generation`, document counters, cursor/head/lag, loss and unresolved
counts, projection-row and unclassified-event counters, Influx reconciliation
and pending-part counters, `remote_pending`, last success, and a redacted last
error. `pending` is
source-ring byte lag; `remote_pending` is the count accepted by a mandatory
local spool but not yet acknowledged by its server. `ready` requires both to be
zero; runtime health remains separate. The ordered `warnings` array uses stable
operator codes: `lag`, `retrying`, `placeholder`, `loss`, `spool_pressure`,
`schema_or_storage_fault`, and `shutdown_pending`. Use the adjacent counters
and redacted error for the exact cause; a warning is not a substitute for those
measurements.

## Configuration

Connection strings and tokens are named by TOML but read from environment
variables. Never store them in the project:

```toml
[runtime.openot.persistence]
enabled = true
backend = "postgresql"
batch_size = 256
flush_interval_ms = 250
queue_capacity = 4096
shutdown_timeout_ms = 5000
retry_max_attempts = 20
retry_initial_ms = 250
retry_max_ms = 30000
retry_multiplier = 2

[runtime.openot.persistence.postgresql]
connection_url_env = "TRUST_OPENOT_DATABASE_URL"
schema = "trust_logging"
tls = "require"
ca_cert_path = "certs/openot-database-ca.pem"
```

The same shape applies to `timescaledb`. The `mysql` table uses `database`
instead of `schema`; `sqlserver` uses `schema`. InfluxDB 3 uses `host_env`,
`token_env`, `database`, `spool_path`, `max_bytes`, and `ca_cert_path`. See the shipped
`examples/openot_multi_program/runtime.*.toml` files for complete parse-tested
configurations.

### TLS

Every database connection uses TLS 1.2 or 1.3 with rustls, and offers the
post-quantum key exchange X25519MLKEM768 first
([runtime.toml](../reference/config/runtime-toml.md#post-quantum-key-exchange)).
A PostgreSQL or TimescaleDB connection requires TLS whatever the `sslmode` of
its connection URL says, so a server without TLS is refused. Leave `sslmode`
out of the URL or set it to `require`; a URL with `sslmode=disable` is refused
before any connection.

`ca_cert_path` names a file of the certificates that signed the database
server's certificate. It may hold several. A file that holds no certificate,
one that cannot be read, or a section that is not a certificate faults
persistence. SQL Server reads the file by the
extension of its name: `.pem` or `.crt` for PEM, `.der` for one DER
certificate. With another name the runtime does not start, and its error names
the file.

PostgreSQL, TimescaleDB and SQL Server trust each certificate of that file
together with the certificates that the computer trusts. The runtime reads the
computer's certificates once, when it first needs them, so restart the runtime
after installing one there. MySQL trusts each certificate of the file together
with the certificate authorities built into its client library, which are
Mozilla's list. InfluxDB 3 trusts the file's certificates alone.

The server's certificate must:

- name the host name or address of the connection URL among its subject
  alternative names. A certificate that names it only in its common name is
  refused. A SQL Server connection string's `HostNameInCertificate` names the
  host to check in its place ([SQL Server](openot-database-sqlserver.md)).
- be an X.509 version 3 certificate of a server, not of a certificate
  authority. A certificate whose basic constraints say `CA:TRUE` is refused as
  the server's certificate, even when `ca_cert_path` holds it. A self-signed
  certificate made with `openssl req -x509` is such a certificate, so sign the
  server's certificate with a certificate authority of your own instead.
- have an RSA key of 2048 to 8192 bits, an ECDSA key on P-256, P-384 or P-521,
  or an Ed25519 key, and be signed with SHA-256, SHA-384 or SHA-512.

These commands, run in a Bash shell with OpenSSL, make a certificate authority
and a certificate for a server reached as `db.plant.example`. Name every host
name (`DNS:`) and address (`IP:`) that the connection URLs use in
`subjectAltName`:

```bash
openssl req -x509 -newkey rsa:3072 -sha256 -days 3650 -nodes \
  -keyout ca.key -out ca.pem -subj "/CN=Plant database CA" \
  -addext "keyUsage=critical,keyCertSign,cRLSign"
openssl req -newkey rsa:3072 -sha256 -nodes \
  -keyout server.key -out server.csr -subj "/CN=db.plant.example"
cat > server.ext <<'EOF'
subjectAltName=DNS:db.plant.example
keyUsage=critical,digitalSignature,keyEncipherment
extendedKeyUsage=serverAuth
EOF
openssl x509 -req -sha256 -days 825 -in server.csr -CA ca.pem -CAkey ca.key \
  -CAcreateserial -extfile server.ext -out server.crt
openssl verify -x509_strict -purpose sslserver -verify_hostname db.plant.example \
  -CAfile ca.pem server.crt
```

The last command checks the result and prints `server.crt: OK`.

`server.crt` and `server.key` go to the database server, and `ca.pem` is the
runtime's `ca_cert_path`. Keep `ca.key` away from both, since it can sign a
certificate that the runtime trusts.

When the database server refuses the TLS handshake or offers no TLS, or the
runtime refuses its certificate, persistence faults at once instead of
retrying. The status's last error names the reason after the database's name,
such as `selected OpenOT persistence backend operation failed: PostgreSQL TLS
certificate is a CA certificate`. Fix what it names, then restart the runtime:

| The status names | Check |
| --- | --- |
| `TLS certificate issuer not trusted` | `ca_cert_path` holds the certificate authority that signed the server's certificate. |
| `TLS certificate does not name the host` | The certificate's `subjectAltName` names the host name or address of the connection URL. |
| `TLS certificate is a CA certificate` | The server's certificate is not a certificate authority's. Sign it with an authority of your own, as above. |
| `TLS certificate is not version 3` | The certificate is an X.509 version 3 certificate. |
| `TLS certificate signature algorithm not supported` | The certificate's key and signature are among those listed above. |
| `TLS certificate not for server authentication` | The certificate's `extendedKeyUsage`, when it has one, includes `serverAuth`. |
| `TLS certificate signature invalid`, `TLS certificate malformed` or `TLS certificate refused` | The certificate itself: make it again. |
| `TLS handshake refused by the server` or `TLS server offers no supported version or cipher suite` | The server allows TLS 1.2 or 1.3. |
| `host name not valid for TLS` | The host of the connection URL is a host name or an IP address. |
| `server without TLS` | The MySQL server's TLS is turned on. |
| `TLS handshake failed` | The server's TLS settings. |

A status that names the step, such as `SQL Server connect with required TLS`,
comes from SQL Server, whose client does not say why TLS failed, or from a
PostgreSQL or TimescaleDB server without TLS. Check the server's TLS settings
and its certificate against the list above. A connection lost during the
handshake is retried as any lost connection is.

A certificate that is not yet valid or has expired is retried too, because the
computer's clock decides it: a PLC that sets its clock from a time server only
after it starts refuses a certificate issued since it last ran, until its clock
is set. The status then names `TLS certificate not yet valid` or
`TLS certificate expired`. If the retries run out first, persistence faults, so
check the clock of the computer that runs the runtime, then the certificate's
dates. A server's
`internal_error` alert, a failure of the server itself, is retried as well
(`TLS server internal error`), as is a message that the runtime or the server
cannot decrypt or verify, which happens when it was corrupted in the network
(`TLS message corrupted`). SQL Server's client passes these failures on only
as a message's text, which the runtime does not rely on, so a SQL Server
connection faults at once on them too.

PostgreSQL binds SCRAM-SHA-256-PLUS authentication to the server's certificate
(`tls-server-end-point`) when the server offers it and the certificate is
signed with RSA or ECDSA and SHA-256 or SHA-384, or with RSA and SHA-512, as
the commands above sign it. A certificate signed otherwise, such as with ECDSA
and SHA-512, RSA-PSS or Ed25519, gets SCRAM-SHA-256 without that binding.

SQL Server connections with `tls = "require"` use encrypted TDS 7.4, over
which SQL Server speaks TLS 1.2 only, so they negotiate classical ECDHE. With
`tls = "strict"`, TDS 8.0's strict encryption for SQL Server 2022 and later,
they negotiate TLS 1.3 when the server allows it and offer the hybrid first; a
server whose TLS library has no ML-KEM negotiates X25519, as SQL Server 2025 on
Linux did with the OpenSSL 3.0 of its Ubuntu 22.04 image, and a server that
allows only TLS 1.2 negotiates classical ECDHE ([SQL
Server](openot-database-sqlserver.md)).

## Inspect and operate

For SQL products, normal operator queries use descriptive public objects. For
example:

```sql
SELECT event_name, COUNT(*) AS event_count
FROM event_log
GROUP BY event_name
ORDER BY event_name;

SELECT value_name, value_type, exact_value, unit, quality, received_time
FROM logged_values
ORDER BY received_time DESC;

SELECT condition, lifecycle_action, condition_class, received_time
FROM alarm_history
ORDER BY received_time DESC;
```

`logging_records` and `logging_checkpoint` are internal durability/recovery
objects. They retain canonical JSON and the durable cursor, but application and
operator reports normally do not query them. InfluxDB 3 exposes the same public
measurement names and keeps its internal spool in local SQLite.

### Product-native checks

PostgreSQL and TimescaleDB:

```bash
psql "$TRUST_OPENOT_DATABASE_URL" -c \
  'SELECT event_name,count(*) FROM trust_logging.event_log GROUP BY 1 ORDER BY 1'
psql "$TRUST_OPENOT_DATABASE_URL" -c \
  'SELECT extversion FROM pg_extension WHERE extname = '\''timescaledb'\'''
```

For TimescaleDB also verify `event_log`, `logged_values`, `alarm_history`,
`message_log`, and `state_history` in
`timescaledb_information.hypertables`. Configure retention/compression only
after the audit-retention owner has approved it; those policies are not created
implicitly by truST.

MySQL or MariaDB:

```bash
mysql --ssl-mode=VERIFY_CA --ssl-ca=certs/openot-database-ca.pem \
  "$TRUST_OPENOT_DATABASE_URL" -e \
  'SELECT event_name,count(*) FROM event_log GROUP BY 1 ORDER BY 1'
```

Check `SELECT VERSION()` and retain separate acceptance evidence for MySQL and
MariaDB. Sharing the adapter does not make them the same tested product.

SQL Server:

```bash
sqlcmd -N -S localhost -d master -Q \
  'SELECT event_name,COUNT_BIG(*) FROM trust_logging.event_log GROUP BY event_name ORDER BY event_name'
```

Install the database CA in the client trust store first. truST's adapter always
requires CA-verified encryption.

InfluxDB 3:

```bash
curl --fail --cacert certs/openot-influx-ca.pem \
  -H "Authorization: Bearer $TRUST_OPENOT_INFLUX_TOKEN" \
  --get "$TRUST_OPENOT_INFLUX_HOST/api/v3/query_sql" \
  --data-urlencode 'db=trust_logging' \
  --data-urlencode 'q=SELECT event_name,count(*) FROM event_log GROUP BY event_name ORDER BY event_name'
sqlite3 history/trust-logging-influx-spool.sqlite3 \
  'SELECT delivered,count(*) FROM logging_delivery_spool GROUP BY delivered;'
```

To test recovery, stop only the selected database service, confirm runtime
status changes to `retrying` (or that the Influx spool pending count rises),
restart the same service, and wait for cursor/head equality. Do not change the
TOML backend during an outage; truST does not silently fail over.

Back up both documents and checkpoint consistently. For SQLite and the Influx
spool, use the SQLite online backup mechanism or stop the runtime cleanly before
copying. For server databases, use the vendor's transaction-consistent backup.
Restore into schema generation 1 and validate the document count, canonical
JSON, and checkpoint before reconnecting a producer. Every backend and the
InfluxDB durable spool use the same initial schema generation, 1. Database
persistence did not ship before this generation, so truST does not migrate
pre-release development databases. Back them up if needed, remove or recreate
the selected truST logging schema/database/spool, and let the runtime initialize
generation 1. Retention is operator owned; do not delete
checkpoint state or remove documents that remain inside an audit retention
period.

The tables and columns are implementation-owned by truST. Do not
treat undocumented columns as a stable integration API; consume documented
public objects or a documented export boundary. Canonical JSON remains an
internal recovery authority, not the ordinary query model.

## Example and verification

The repository's `examples/openot_multi_program/` canonical example uses
the same Structured Text workload for SQLite, PostgreSQL, TimescaleDB, MySQL,
MariaDB, SQL Server, and InfluxDB 3. Each backend must pass its real vendor
server test, native query, outage/recovery check, and canonical-document
comparison on the exact release candidate before it is listed as released
support.
