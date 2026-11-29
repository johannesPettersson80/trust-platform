### Fixed

- The OSCAT example `tunnel_oven_strategy_observer` heated its zone in proportion to the error alone, so the zone
  would settle far below its setpoint; it published an overtemperature event in every scan while the switch was open,
  and a test pinned that; its alarm output stayed on after the first event for good; the OOP program set the oven up
  in every scan; and the safe state left the heat command as it was. Both projects now heat the zone with OSCAT's PID
  controller to the active profile's setpoint (KP 2 % per K, TN 30 s), cut the heat while the overtemperature switch
  is open and publish one event per opening; each OOP profile holds its setpoint and conveyor speed for the oven's one
  controller, and the event bus calls the subscribers that subscribed to it. The alarm output follows the switch, and
  the safe state sets the heat to 0. New multi-cycle tests on a simulated zone warm it up for bread, switch to pizza
  and open the overtemperature switch, with the values worked out before the run.

### Changed

- The OSCAT example `tunnel_oven_strategy_observer` walks through both of its projects step by step, with the output
  of real test runs. The two short READMEs of its projects are gone.
