### Fixed

- The OPC UA server published only the configuration's globals, so an `[runtime.opcua] expose` pattern that named a
  program instance's variable, such as `App.Speed`, matched nothing; and it published a global marked
  `{attribute 'hide'}`. The server now publishes the globals and then each program instance's own variables as
  `Instance.Variable`, as CODESYS's symbol configuration and TwinCAT's OPC UA publish program variables, leaves hidden
  variables out, and keeps the globals first within `max_nodes`. The `runtime.toml` reference and the OPC UA page say
  what `expose` matches.
