### Fixed

- A cycle trace holds the values that MQTT mappings, ADS points and OPC UA client points give the
  program, so that a replay computes what the PLC computed (specification 48 RU-59).
- A replay gives the program the values of its links as they were recorded, also one that the program could not
  have written itself, such as a `REAL` that is no number. A recorded value of an enumeration is the value of that
  name in the replayed build, also when the build gives the name another number (specification 48 RU-60).
