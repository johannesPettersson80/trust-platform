### Fixed

- After `config.set` turns the web interface off, the runtime's topology (Devices & Connections)
  keeps listing its web endpoint, connected at the address it serves, until the restart that the
  change waits for. It dropped the endpoint at once and so hid a web interface that still served.
