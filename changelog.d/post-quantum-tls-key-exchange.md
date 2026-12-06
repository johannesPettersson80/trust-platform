### Security

- HTTPS requests now offer the hybrid post-quantum key exchange X25519MLKEM768 first, as truST's other
  TLS connections do: alert webhooks, InfluxDB 3, calls to other runtimes, toolchain downloads, the HMI
  Builder's deployment and `trust-dev rust audit`. Before, such a request offered classical key
  exchange only, unless its program had set up TLS for something else first, so traffic recorded now
  could be decrypted later with a quantum computer. A server without the hybrid still connects with
  X25519.
