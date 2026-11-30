(*
  Auto-generated runtime entry for sine-wave-level.blockly.json.
  This wrapper is used to run visual editors through the Structured Text debugger path.
*)

PROGRAM PRG_sine_wave_level_VISUAL
fb_sine_wave_level();
END_PROGRAM

CONFIGURATION CFG_sine_wave_level_VISUAL
VAR_GLOBAL
  fb_sine_wave_level : FB_sine_wave_level_BLOCKLY;
  ld_io_QX0_0 AT %QX0.0 : BOOL;
END_VAR
  RESOURCE RES_sine_wave_level_VISUAL ON PLC
    TASK TASK_sine_wave_level_VISUAL(INTERVAL := T#20ms, PRIORITY := 1);
    PROGRAM PLC_PRG_sine_wave_level WITH TASK_sine_wave_level_VISUAL : PRG_sine_wave_level_VISUAL;
  END_RESOURCE
END_CONFIGURATION
