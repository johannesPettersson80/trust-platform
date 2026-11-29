(*
  Auto-generated runtime entry for count-presses.blockly.json.
  This wrapper is used to run visual editors through the Structured Text debugger path.
*)

PROGRAM PRG_count_presses_VISUAL
fb_count_presses();
END_PROGRAM

CONFIGURATION CFG_count_presses_VISUAL
VAR_GLOBAL
  fb_count_presses : FB_count_presses_BLOCKLY;
  ld_io_IX0_0 AT %IX0.0 : BOOL;
  ld_io_IX0_1 AT %IX0.1 : BOOL;
  ld_io_QX0_0 AT %QX0.0 : BOOL;
END_VAR
  RESOURCE RES_count_presses_VISUAL ON PLC
    TASK TASK_count_presses_VISUAL(INTERVAL := T#20ms, PRIORITY := 1);
    PROGRAM PLC_PRG_count_presses WITH TASK_count_presses_VISUAL : PRG_count_presses_VISUAL;
  END_RESOURCE
END_CONFIGURATION
