### Fixed

- OSCAT example `water_booster_pump_station` picks the lead by run time, controls the speed with OSCAT's PID,
  stages the lag pump in and out, counts run seconds and raises each alarm once. It emptied its alarm
  historian in every scan, never rotated the lead, never ran the lag pump, and its classic project had no
  pressure control. New outputs: the speed command (`%QW2`) and the last alarm code (`%QW4`).
