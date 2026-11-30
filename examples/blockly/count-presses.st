(*
  Auto-generated from blockly source: count-presses.blockly.json
  Source of truth is the visual file unless migrated fully to ST.
*)
FUNCTION_BLOCK FB_count_presses_BLOCKLY
VAR_EXTERNAL
  ld_io_IX0_0 : BOOL;
  ld_io_IX0_1 : BOOL;
  ld_io_QX0_0 : BOOL;
END_VAR


VAR
  done : BOOL;
  presses : CTU;
END_VAR

(* Generated from Blockly *)

presses(CU := ld_io_IX0_0, R := ld_io_IX0_1, PV := 5);
done := presses.Q;
ld_io_QX0_0 := done;

END_FUNCTION_BLOCK
