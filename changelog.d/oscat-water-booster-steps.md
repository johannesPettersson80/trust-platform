### Fixed

- The OSCAT example `water_booster_pump_station` set its station up again in every scan, which emptied the alarm
  historian each time; its pumps' run hours never counted, so the lead never changed; the lag pump never reached an
  output; the OOP mediator stopped and restarted the running pumps in every scan; alarms were published in every scan
  while their condition held; and the classic project had no pressure control. Both projects now pick the lead, the
  healthy pump with the fewest run seconds, at each start and when the lead faults; control the shared speed with
  OSCAT's PID controller; start the lag pump after 10 s at 95 % or more and stop it after 10 s at 40 % or less; count
  each pump's run seconds with OSCAT's run-time meter; and raise each alarm once. The OOP alarm bus now calls the
  subscribers that subscribed to it. New outputs: the speed command (`%QW2`) and the last alarm code (`%QW4`); the
  safe state stops all three pumps. New multi-cycle tests on a simulated header stage the lag pump in and out, rotate
  the lead at the next start, replace a faulted lead and stop on a dry run.

### Changed

- The OSCAT example `water_booster_pump_station` walks through both of its projects step by step, with the output of
  real test runs. The two short READMEs of its projects are gone.
