(*
  Auto-generated from blockly source: traffic-light.blockly.json
  Source of truth is the visual file unless migrated fully to ST.
*)
FUNCTION_BLOCK FB_traffic_light_BLOCKLY
VAR_EXTERNAL
  ld_io_QX0_0 : BOOL;
  ld_io_QX0_1 : BOOL;
  ld_io_QX0_2 : BOOL;
END_VAR


VAR
  timer_q : BOOL;
  phase : INT;
  red : BOOL;
  yellow : BOOL;
  green : BOOL;
  phase_timer : TON;
END_VAR

METHOD PRIVATE show
VAR_INPUT
  red : BOOL;
  yellow : BOOL;
  green : BOOL;
END_VAR
ld_io_QX0_0 := red;
ld_io_QX0_1 := yellow;
ld_io_QX0_2 := green;
END_METHOD

(* Generated from Blockly *)

phase_timer(IN := (NOT timer_q), PT := T#2000ms);
timer_q := phase_timer.Q;
IF timer_q THEN
  phase := (phase + 1);
  IF (phase >= 4) THEN
    phase := 0;
  END_IF;
END_IF;
IF (phase = 0) THEN
  show(red := TRUE, yellow := FALSE, green := FALSE);
ELSIF (phase = 1) THEN
  show(red := TRUE, yellow := TRUE, green := FALSE);
ELSIF (phase = 2) THEN
  show(red := FALSE, yellow := FALSE, green := TRUE);
ELSE
  show(red := FALSE, yellow := TRUE, green := FALSE);
END_IF;

END_FUNCTION_BLOCK
