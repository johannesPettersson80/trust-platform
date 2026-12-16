### Fixed

- Start, Update and Debug now wait for the fix of an error in `io.toml`, `simulation.toml`, `ads.toml`,
  `opcua_client.toml`, `.trust-lsp.toml` or `trustlsp.toml`, as they did for `runtime.toml`, and their reason names
  the file in error, such as `Fix io.toml to start.` or `Fix trust-lsp.toml to debug.`, instead of always
  `runtime.toml`. A page of the HMI with such a name, such as `hmi/pages/io.toml`, does not count as the file.
