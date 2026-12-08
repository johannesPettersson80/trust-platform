### Fixed

- The OPC UA server publishes each program instance's variables as `Instance.Variable` after the globals, as
  CODESYS and TwinCAT do, so an `expose` pattern such as `App.Speed` matches; it published the globals only.
  Variables marked `{attribute 'hide'}` are left out.
