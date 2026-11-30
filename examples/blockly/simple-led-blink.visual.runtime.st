(*
  Auto-generated runtime entry for simple-led-blink.blockly.json.
  This wrapper is used to run visual editors through the Structured Text debugger path.
*)

PROGRAM PRG_simple_led_blink_VISUAL
fb_simple_led_blink();
END_PROGRAM

CONFIGURATION CFG_simple_led_blink_VISUAL
VAR_GLOBAL
  fb_simple_led_blink : FB_simple_led_blink_BLOCKLY;
  ld_io_QX0_0 AT %QX0.0 : BOOL;
END_VAR
  RESOURCE RES_simple_led_blink_VISUAL ON PLC
    TASK TASK_simple_led_blink_VISUAL(INTERVAL := T#20ms, PRIORITY := 1);
    PROGRAM PLC_PRG_simple_led_blink WITH TASK_simple_led_blink_VISUAL : PRG_simple_led_blink_VISUAL;
  END_RESOURCE
END_CONFIGURATION
