### Security

- `curve25519-dalek` is 5.1.0 in every lock, for RUSTSEC-2026-0620: its AVX-512 backend could compute a wrong
  scalar multiplication with an attacker-chosen point, which image signature checks rest on. The release
  packages build without that backend, but a host-native build (`-C target-cpu=native`) on an AVX-512 computer
  selected it. A test keeps every lock at 5.1.0 or later.
