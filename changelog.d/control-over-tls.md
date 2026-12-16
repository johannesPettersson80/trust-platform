### Added

- A runtime can be controlled from another computer over TLS: a `tls://<address>:<port>` control
  endpoint, which needs `[runtime.tls]` and a control token (specification 11 §6.8.0b).
  `trust-runtime tls generate --project <folder>` makes the runtime's self-signed certificate and
  prints its SHA-256, and `trust-runtime ctl --endpoint tls://… --cert-sha256 <sum>` (or
  `TRUST_CTL_CERT_SHA256`) trusts exactly that certificate. A client on the runtime's own computer
  takes the sum from the project's endpoint file, and a client given a `tls://` endpoint without a
  sum the one that truST's known runtimes, `tls/known_runtimes` in truST's data folder, record for
  it.
