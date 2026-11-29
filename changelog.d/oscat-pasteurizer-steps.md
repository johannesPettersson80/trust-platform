### Fixed

- The OSCAT example `pasteurizer_quality_chain` checked the flow the wrong way round: it forwarded product only at
  100 l/min or more, while more flow means less time in the holding tube, so under-held product went forward. It took
  the hold as an input word, which its program fixed at 15 s, so cream, which needs 20 s, never went forward; it
  forwarded the moment the checks passed; and it ran its escalation chain in every scan of a divert. Both projects now
  forward only when the temperature at the tube's end has been at least the recipe's, and the flow at most the limit
  that still gives the hold through the 50 l tube (200 l/min for milk, 150 l/min for cream), for the whole hold time,
  and divert at once otherwise; the OOP template derives the flow limit from the recipe's hold, and each new divert
  goes once through the chain. The OOP program reads the temperature in tenths of a degree, and its safe state also
  opens the divert valve. New multi-cycle tests forward, divert and escalate, with every cycle worked out by hand.

### Changed

- The OSCAT example `pasteurizer_quality_chain` walks through both of its projects step by step, with the output of
  real test runs. The two short READMEs of its projects are gone.
