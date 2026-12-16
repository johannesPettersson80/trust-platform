### Fixed

- The debugger's variables and the OPC UA server no longer show what truST keeps in a program
  instance under an internal name: a program method's `VAR_STAT` variables
  (`__STAT::Main::Tally::calls`) and the trigger of an `R_EDGE` or `F_EDGE` input (`__TRIG_start`)
  (specification 44 §5.7).
