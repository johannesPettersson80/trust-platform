(*
  Auto-generated from blockly source: simple-led-blink.blockly.json
  Source of truth is the visual file unless migrated fully to ST.
*)
FUNCTION_BLOCK FB_simple_led_blink_BLOCKLY
VAR_EXTERNAL
  ld_io_QX0_0 : BOOL;
END_VAR


VAR
  timer_q : BOOL;
  led_state : BOOL;
  timer : TON;
END_VAR

(* Generated from Blockly *)

timer(IN := (NOT timer_q), PT := T#500ms);
timer_q := timer.Q;
IF timer_q THEN
  led_state := (NOT led_state);
END_IF;
ld_io_QX0_0 := led_state;

END_FUNCTION_BLOCK
