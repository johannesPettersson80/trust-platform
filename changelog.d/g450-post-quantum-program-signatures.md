### Security

- Program images can carry a post-quantum signature: algorithm 3 signs with Ed25519 and SLH-DSA-SHA2-128s
  (FIPS 205) together, and a device admits the image only when both verify. A trusted key in `device.toml`'s
  `[signing] trusted_keys` can be 128 hexadecimal digits, trusting only programs signed with both; a 64-digit
  key trusts what its Ed25519 key signs either way.
