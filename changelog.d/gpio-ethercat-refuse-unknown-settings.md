### Changed

- The `gpio` and `ethercat` I/O drivers refuse a setting in `io.toml` that they do not take, as the other
  drivers do, and name it with the settings that its table takes, such as `io.params.inputs[0].debounce:
  unknown key; a gpio input takes address, debounce_ms, invert, line and pin`. Before, they dropped a
  misspelt setting without a word, such as `debounce` for `debounce_ms` or a module's `channel` for
  `channels`. An `ethercat` driver still takes the `selected_channels` that Devices & Connections writes, and a
  `gpio` driver's `chip` and `sysfs_base` must be text (specification 11 §6.5).
