### Fixed

- In Devices & Connections, exposing chosen globals through the OPC UA server or the ADS server no
  longer rewrites the server's settings. With anonymous access on, Expose deleted the server's stored
  OPC UA login. With it off, Expose was refused, so no global could be exposed through a server that
  requires a login. Expose now adds the chosen globals to the server's lists in `runtime.toml` and
  keeps every other setting, the login and whether the server is enabled among them. A disabled OPC
  UA server that the project stores is no longer overwritten with the settings of the server that
  the running runtime reports.
