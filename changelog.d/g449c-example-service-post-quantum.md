### Security

- The example `rust_service` fetches its price with rustls on the aws-lc-rs provider, so that a
  price source reached over `https` gets the hybrid post-quantum key exchange X25519MLKEM768 first,
  as truST's own connections do. Before, it used ureq's default provider, ring, which offers
  classical key exchange only. Its README and the Rust guide say how a service does the same.
