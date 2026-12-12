### Added

- Each release publishes truST for Linux ARMv7, 32-bit ARM with hardware floating point
  (`linux-armhf`): `trust-runtime-linux-armhf.tar.gz`, `trust-lsp-linux-armhf.tar.gz`, the VS Code
  extension for `linux-armhf` and the toolchain bundle `trust-toolchain-linux-armhf.tar.gz`, with
  which such a computer builds its own programs (specification 24; specification 44 §4.6). The
  project CI image (`docker/ci/trust-runtime-ci.Dockerfile`) also builds for `linux/arm/v7`.

### Changed

- The toolchain bundle of Linux ARMv7 is the largest, as rustup's ARMv7 compiler links LLVM twice:
  the download is now about 185 to 285 MB and the installed toolchain about 605 to 835 MB,
  depending on your computer, as `trust-runtime` says before it installs the toolchain.
- `trust-runtime toolchain bundle` refuses a toolchain folder whose compiler is for another
  platform's computers, naming both, rather than writing a bundle that cannot run where it is
  installed (specification 44 §4.6).
