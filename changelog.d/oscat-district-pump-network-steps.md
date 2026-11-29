### Fixed

- The OSCAT example `district_pump_network_proxy_mediator` dropped a stale remote demand to zero, so a district
  whose link failed lost its supply as the pump slowed; the classic program called its block twice per scan, and the
  OOP program set the mediator up in every scan. Both projects now keep a stale remote demand at its last fresh
  value and count it towards the stale alarm, the OOP remote proxy answering for its station while the link is
  stale, and the OOP safe state sets the pump's speed to 0. A new multi-cycle test loses north's link and lets east's
  go quiet, with every value worked out by hand.

### Changed

- The OSCAT example `district_pump_network_proxy_mediator` walks through both of its projects step by step, with the
  output of real test runs. The two short READMEs of its projects are gone.
