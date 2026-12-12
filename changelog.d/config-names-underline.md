### Added

- In VS Code, a variable's name in a configuration file that names nothing in the program is
  underlined, and Problems says why, such as ``Program instance `Main` has no variable `Sped`.``
  (specification 25 §12.6). It is an error where the runtime would refuse to start, for an MQTT
  `tag` in `io.toml` and a point's `var` in `opcua_client.toml` and `ads.toml`, and a warning in the
  mesh's `publish` and `subscribe` in `runtime.toml`, which the runtime leaves out. A name of
  something that its setting does not take, such as a global in an MQTT `tag`, or of an instance,
  which holds no value of its own, is underlined too. The underline follows the program's sources
  as they are typed. A program's `VAR_GLOBAL` is named by its own name, and a namespace's global
  below its namespace, as the runtime names them.
