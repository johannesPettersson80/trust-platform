### Security

- `curve25519-dalek` is 5.1.0 in every lock of the repository, for RUSTSEC-2026-0620: its AVX-512 backend could compute a
  wrong scalar multiplication with an attacker-chosen point, which the image signature checks of `ed25519-dalek` rest on.
  The release packages build without that backend, but a host-native build with `-C target-cpu=native`, as
  `scripts/runtime_host_codegen.sh` makes, selected it on a computer with AVX-512. A test keeps every lock at 5.1.0 or
  later.
