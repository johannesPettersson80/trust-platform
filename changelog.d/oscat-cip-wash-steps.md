### Fixed

- The OSCAT example `cip_wash_state` walks through both of its projects step by step, with the output of real
  test runs. Its controllers could wash once per PLC start: done and aborted were final states, so a second wash
  needed a restart, and after an abort the drain valve and the alarm stayed on for good. A finished wash now waits
  for the next start, and an abort holds until the operator acknowledges it on a new input, `AcknowledgeCommand`
  (`%IX0.4`). The cycle counter counted only the first wash, as its input never fell; it now counts each. The OOP
  program reacted to the level of its start and step-complete inputs, so a stuck step-complete input ran through
  the caustic wash and every step after it; it now reacts to their rising edges. The classic program set its
  controller up in every scan; it does it once. The two short READMEs of its projects are gone.
