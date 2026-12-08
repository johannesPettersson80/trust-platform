### Security

- The example `rust_service` fetches its price with rustls on aws-lc-rs, so an `https` source gets the hybrid
  post-quantum key exchange first; ring offers classical key exchange only. Its README and the Rust guide show
  how.
