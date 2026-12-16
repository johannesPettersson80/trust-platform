### Fixed

- An edit that the runtime makes in a configuration file written with Windows' line ends (`\r\n`) keeps them on
  every line: the Web IDE's and the standalone IDE's edits and text saves of `io.toml`, the Web IDE's settings and
  the console's control settings in `runtime.toml`, and the connections that Devices & Connections and the ADS symbol
  import set in `ads.toml` and `opcua_client.toml`. Such an edit wrote every line with `\n`, so that a version control
  system showed each line of the file as changed. The Web IDE shows `io.toml` with the file's own line ends too.
