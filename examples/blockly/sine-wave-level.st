(*
  Auto-generated from blockly source: sine-wave-level.blockly.json
  Source of truth is the visual file unless migrated fully to ST.
*)
FUNCTION_BLOCK FB_sine_wave_level_BLOCKLY
VAR_EXTERNAL
  ld_io_QX0_0 : BOOL;
END_VAR


VAR
  angle : INT;
  level : REAL;
  rounded_level : DINT;
END_VAR

(* Generated from Blockly *)

angle := (angle + 10);
IF (angle >= 360) THEN
  angle := 0;
END_IF;
level := (50 + (50 * SIN((INT_TO_REAL(angle) * 0.0174532925199433))));
rounded_level := REAL_TO_DINT(level);
ld_io_QX0_0 := (rounded_level > 75);

END_FUNCTION_BLOCK
