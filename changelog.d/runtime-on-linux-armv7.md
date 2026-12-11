### Added

- `trust-runtime` runs on Linux ARMv7, 32-bit ARM with hardware floating point
  (`armv7-unknown-linux-gnueabihf`), with its compiled programs, on an ARMv7-A CPU that has the 32
  double-precision registers of VFPv3-D32: the Cortex-A7, A8, A15 and A17, and the A9 with NEON.
  On a CPU with only 16 of them, such as NVIDIA's Tegra 2, it ends at its start with an error that
  names them, rather than with an illegal instruction.
