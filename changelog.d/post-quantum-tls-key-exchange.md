### Security

- HTTPS requests offer the hybrid post-quantum key exchange X25519MLKEM768 first, as truST's other TLS
  connections do: alert webhooks, InfluxDB 3, calls to other runtimes, toolchain downloads, the HMI Builder's
  deployment and `trust-dev rust audit`. They offered classical key exchange only, so recorded traffic could
  be decrypted later.
