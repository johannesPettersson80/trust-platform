### Fixed

- In Devices & Connections, `Browse channels` of an EtherCAT bus on the canvas now lists the bus's
  modules and channels. It listed nothing, because the canvas sent the bus's settings as the
  browse's target, which the runtime refuses. The pane of an EtherCAT SubDevice that a search found
  now lists the project's bus on that SubDevice's adapter, or says why there is none. A failed
  browse is titled with what was browsed, such as `EtherCAT browse failed`, `OPC UA server browse
  failed` or `ADS server browse failed`; each was titled `OPC UA browse failed`.
