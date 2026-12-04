### Security

- Program images can carry a post-quantum signature: algorithm 3 signs an image with Ed25519 and
  with SLH-DSA-SHA2-128s (FIPS 205) together, and a device admits it only when both signatures
  verify. Every device and `trust-runtime` on a computer verify it. A trusted key in
  `[signing] trusted_keys` of `device.toml` can now be 128 hexadecimal digits, a signer's Ed25519
  and SLH-DSA public keys, which trusts only programs signed with both; a key of 64 digits trusts
  the programs its Ed25519 key signs either way. A device that receives a program reads where its
  signature starts from the program's section table. `trust-runtime build` still signs with Ed25519
  alone.
