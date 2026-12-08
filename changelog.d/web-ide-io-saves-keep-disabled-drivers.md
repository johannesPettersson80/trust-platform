### Fixed

- A save of the I/O configuration from the Web IDE that a runtime serves (Hardware and Settings),
  through `POST /api/io/config` or from the runtime-cloud I/O page no longer enables a driver that
  was disabled, as Devices & Connections' Disable leaves one: every save wrote each driver enabled,
  so the runtime started the disabled driver at its next start. A read now gives each driver's
  `enabled`, and a save keeps the flag of each driver that names none, also one that it names by
  another of its names, such as `mqtt` for a stored `mqtt-tcp` (specification 11, I/O configuration
  routes). The standalone IDE (`trust-runtime ide serve`) does not keep it yet.

### Added

- The `io.toml` reference documents a driver's `enabled = false`, which keeps the driver configured
  without starting it.
