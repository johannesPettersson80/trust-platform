### Added

- In VS Code, hovering a setting of a `modbus-tcp`, `mqtt`, `gpio` or `ethercat` driver inside `params` in
  `io.toml`, such as `unit_id`, `broker`, a point's `scale`, Sparkplug B's `group_id`, a GPIO input's
  `debounce_ms` or an EtherCAT module's `model`, shows what it is: its full name, the kind of value it takes,
  whether the driver needs it, what it does, and its default and allowed values. The driver that the
  setting's entry names describes it.
