### Fixed

- The OSCAT example `boiler_room_heating_plant` walks through both of its projects step by step, with the output
  of real test runs, and tests its supply-deviation alarm in simulated time. Its OOP station kept the boilers'
  enable outputs on after a stop or a permissive trip (gas pressure, low water, emergency stop), because the
  record that drives them kept the last load; a stop now clears it. Its safe state now switches the lag boiler's
  enable off as well as the lead's. Both versions raised the permissive alarm in every scan while a permissive
  failed, and the OOP station the deviation alarm in every scan while it lasted; each is now raised once. The
  deviation alarm could never clear (its band ended at 0 K); it now clears below 10 K and raises again on the next
  excursion. The classic room restarted by itself when a tripped permissive returned, and the OOP program while
  the operator held the start command; both now need a new start. Both programs set their objects up once, and
  the classic room's two filters, which nothing fed, are gone. The two short READMEs of its projects are gone.
