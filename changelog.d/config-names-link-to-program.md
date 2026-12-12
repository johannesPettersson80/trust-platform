### Added

- In VS Code, a variable's name in a configuration file links to its Structured Text declaration:
  hovering it shows what hovering the declaration shows, and Go to Definition opens the source at
  the declaration (specification 25 §12.6). This works for each name of the mesh's `publish` and
  each value of its `subscribe` in `runtime.toml`, the `tag` of an MQTT mapping in `io.toml`, and
  the `var` of a point in `opcua_client.toml` and `ads.toml`, as the runtime reads each setting: an
  MQTT `tag` names the program instance and its variable, `Main.Speed`, and a point's `var` names a
  global. A name that names nothing in the program shows no hover and goes nowhere.
