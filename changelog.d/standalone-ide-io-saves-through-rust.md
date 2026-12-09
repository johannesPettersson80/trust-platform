### Fixed

- The standalone IDE (`trust-runtime ide serve`) no longer deletes a runtime's I/O drivers. Its
  Settings and Hardware tabs read `io.toml` in the browser and understood only a single `driver`
  or a `drivers = [ … ]` list, not the `[[io.drivers]]` tables that Devices & Connections writes,
  also for one driver, and that truST writes for a disabled driver or for several. For such a
  file Hardware showed none of the runtime's modules, and a Settings save wrote a `simulated`
  driver and the driver that it changed in place of the file's drivers. Settings and Hardware's
  canvas now read and save structured drivers through Rust (specification 11, I/O configuration
  routes).
- A save from Settings, or of a module's settings on Hardware's canvas, in the standalone IDE no
  longer enables a driver that was disabled, as Devices & Connections' Disable leaves one: the
  configuration route keeps each driver's `enabled`.
- The standalone IDE's Hardware tab saves a module's change in the `io.toml` of the runtime that it
  shows. It saved through the IDE's own route, which in a workspace of several runtimes holds no
  runtime's configuration.
- Choosing a runtime in the Web IDE's Hardware tab no longer saves its I/O configuration. Drawing
  the runtime's modules saved them, with each module's default values, 220 ms later.
- A change made on Hardware's canvas just before another runtime is chosen is no longer lost: it is
  saved to the runtime that it was made on before the canvas shows the other one.
- A save of the I/O configuration through the Web IDE's routes replaces `io.toml` whole, through a
  temporary file, so that a stop in the middle of a save no longer leaves the file cut short.
- A refusal of a configuration route shows its message, such as `mqtt: allow_insecure_remote: …`,
  instead of `request failed (400)`.

### Added

- `GET /api/config-ui/io/config` also gives the runtime's I/O configuration as structured drivers,
  `config`, and `POST /api/config-ui/io/config` takes `config` in place of the text.
