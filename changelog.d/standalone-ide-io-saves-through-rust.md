### Fixed

- The standalone IDE (`trust-runtime ide serve`): a Settings or Hardware save of a runtime's I/O
  configuration no longer enables a driver that was disabled, as Devices & Connections' Disable
  leaves one. Both tabs wrote `io.toml` in the browser, keeping only each driver's name and
  parameters; they now save structured drivers through the configuration route, which keeps each
  driver's `enabled` (specification 11, I/O configuration routes).
- The standalone IDE's Hardware tab saves a module's change in the `io.toml` of the runtime that it
  shows. It saved through the IDE's own route, which in a workspace of several runtimes holds no
  runtime's configuration.
- A refusal of a configuration route shows its message, such as `mqtt: allow_insecure_remote: …`,
  instead of `request failed (400)`.

### Added

- `GET /api/config-ui/io/config` also gives the runtime's I/O configuration as structured drivers,
  `config`, and `POST /api/config-ui/io/config` takes `config` in place of the text.
