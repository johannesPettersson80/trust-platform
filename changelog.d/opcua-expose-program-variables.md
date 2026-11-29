### Fixed

- The OPC UA server published only the configuration's globals, so an `[runtime.opcua] expose` pattern that named a
  program instance's variable, such as `App.Speed`, matched nothing. The server now publishes each program instance's
  own variables as `Instance.Variable` as well as the globals, as CODESYS's symbol configuration and TwinCAT's OPC UA
  publish program variables, and the `runtime.toml` reference and the OPC UA page say what `expose` matches.
