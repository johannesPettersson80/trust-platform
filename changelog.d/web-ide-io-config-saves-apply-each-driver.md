### Fixed

- A save of an MQTT module in the Web IDE's Hardware tab no longer makes the project one that
  `trust-runtime validate` and the runtime's start refuse: Hardware wrote the module's empty user
  name and password into `io.toml`, and a user name may not be empty. A save of the I/O
  configuration now leaves out a driver's empty optional values, as Devices & Connections does, so
  the next save also repairs a file that Hardware wrote before (specification 11, I/O configuration
  routes).
- Settings can save the I/O configuration again after Hardware saved such a file: a redacted
  password that stands for an empty stored one keeps no credential, so the save is no longer refused
  as a changed authentication context.
- Devices & Connections keeps an MQTT driver's empty password beside a user name, for a broker that
  takes a user name alone, instead of leaving it out as an empty field, which left the user name
  without its password and made the driver's rules refuse the connection.

### Changed

- `POST /api/io/config`, `POST /api/ide/io/config`, the runtime-cloud I/O saves and `POST
  /api/config-ui/io/config` refuse a driver that its own rules refuse (400), with the driver's
  refusal, `<driver>: <key>: <reason>`, and write nothing; a remote plaintext MQTT broker, for one,
  needs `allow_insecure_remote = true`. The check reads no file that the parameters name, such as
  an MQTT driver's TLS files.
