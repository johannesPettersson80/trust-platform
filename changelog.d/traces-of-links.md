### Fixed

- A cycle trace holds the values that MQTT mappings, ADS points and OPC UA client points give the
  program, so that a replay computes what the PLC computed (specification 48 RU-59).
- A replay gives the program the values of its links as they were recorded, also one that the program could not
  have written itself, such as a `REAL` that is no number. A recorded value of an enumeration is the value of that
  name in the replayed build, also in an array or a structure and when the build gives the name another number
  (specification 48 RU-60).
- The flight recorder's trace holds every force that was set or released. One that changed between two of the recorder's
  parts was missing, and a replay ran without it.
- A replay gives a write or a force at a hierarchical address, such as `%QX1.2.4`, to that address. It went to
  `%QX1.4`. A replay reports a missing address once and skips its writes, forces and releases.
- A replay in a changed build starts with the recorded enumeration values by name and the converted
  marker values. It takes an integer that fits a real exactly and reports a write or force that would
  round a number or cut a text, leaving the variable unchanged.
- A scan held by the debugger ends a recording `paused` even if it then faults. The flight recorder
  starts again without keeping the held scan as a fault trace.
- A chip starts a fresh flight recording when it starts the same installed program again after shutdown.
- A recording that starts after a restart, and every new part of the flight recorder, keeps the input at a
  hierarchical address such as `%IX1.2.3`. Replay could start with the variable's initial value, or with what
  the program had written into the variable, and give a different first output.
- A cycle trace holds the programs without a task too, and a replay runs them. A replay ran the programs
  that a task calls only.
