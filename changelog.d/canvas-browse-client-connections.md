### Fixed

- Browse on a configured OPC UA client or ADS client connection in the Devices & Connections canvas lists the
  server's nodes or the PLC's tags again. The canvas sent the connection's whole settings, which the runtime refused
  (`unknown field`), so the browse listed nothing; it now sends what a browse reads of the one connection.
- An OPC UA client connection that signs in with a user name can be browsed: the runtime takes the login that the
  project stores for the connection, only at that connection's own endpoint and with its own security policy and
  mode.
