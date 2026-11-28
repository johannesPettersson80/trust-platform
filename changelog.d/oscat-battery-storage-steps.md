### Fixed

- The OSCAT example `battery_energy_storage_facade` walks through both of its projects step by step, with the
  output of real test runs: the Facade in front of the rack, the inverter and the alarm bus, and the Observer bus
  that tells every subscriber. Its cabinets raised the fire alarm again in every scan while the fire input stayed
  unhealthy, so the historian counted scans rather than trips; they now raise it once per trip. Its OOP program
  re-enabled the cabinet while the operator held the enable command, also after a fire trip; it now enables it on
  the command's rising edge. Both programs set their objects up once, and the rack's temperature filter, which
  nothing fed, is gone. The two short READMEs of its projects are gone.
