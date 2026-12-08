### Fixed

- OSCAT example `boiler_room_heating_plant`: a stop or a permissive trip switches both boilers off (the OOP
  station kept them on), each alarm is raised once, the deviation alarm clears below 10 K, and a tripped plant
  needs a new start.
