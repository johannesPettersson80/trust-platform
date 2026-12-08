### Fixed

- OSCAT example `district_pump_network_proxy_mediator` keeps a stale remote demand at its last fresh value,
  where a district whose link failed lost its supply, and its OOP safe state stops the pump.
