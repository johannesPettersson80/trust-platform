### Fixed

- The project CI image, `docker/ci/trust-runtime-ci.Dockerfile`, works in a project's own pipeline: it
  installs the truST release that `TRUST_VERSION` names, checked against its `SHA256SUMS`, with its toolchain.
  It built truST with `cargo run`, which needs a truST checkout. The CI guide shows how to use it.
