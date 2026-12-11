### Added

- `trust-runtime build --target armv7` builds a program for Linux on a 32-bit ARMv7 CPU with
  hardware floating point (`armv7-unknown-linux-gnueabihf`), such as the TI AM335x of the
  BeagleBone Black (specification 44 §4.4). Every toolchain bundle now carries this target. The
  program runs on a CPU with the 32 double-precision registers of VFPv3-D32, as every ARMv7 CPU with
  NEON has. truST's runtime for Linux ARMv7 follows in a later release.

### Changed

- The toolchain bundle is about 18 MB larger, as it carries the ARMv7 target: the download is about
  185 to 240 MB and the installed toolchain about 605 to 740 MB, depending on your computer. The
  sizes that `trust-runtime` gives before it installs the toolchain are now measured; they said 195
  to 225 MB and 680 MB.
