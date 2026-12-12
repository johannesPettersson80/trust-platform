### Changed

- An MQTT tag in `io.toml` that names a variable by its name alone, without its program instance, is now
  refused at the start and by `trust-runtime validate`, as specification 32 §5 requires: `tag = "Green"` gives
  `io.params.mappings[0].tag: 'Green' leaves out its program instance: write 'MainInstance.Green'`. The runtime
  used to take the name where exactly one program instance declared it, so the same project stopped starting as
  soon as a second program declared the name. Write each tag as `Instance.Variable`.
