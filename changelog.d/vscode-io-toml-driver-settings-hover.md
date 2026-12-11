### Added

- In VS Code, hovering a setting of a driver inside `params` in `io.toml`, such as `unit_id` of `modbus-tcp`,
  `broker` or a point's `scale` of `mqtt`, a GPIO input's `debounce_ms`, an EtherCAT module's `model`, an
  analog output's `initial`, a PWM output's `frequency_hz`, a counter's `mode` or a CAN bus's `bitrate`, shows
  what it is: its full name, the kind of value it takes, whether the driver needs it, what it does, and its
  default and allowed values. The driver that the setting's entry names describes it. Every driver that takes
  settings describes them: `modbus-tcp`, `mqtt`, `gpio`, `ethercat`, `analog`, `pwm`, `counter` and `can`.
