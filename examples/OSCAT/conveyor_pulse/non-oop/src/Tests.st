TEST_PROGRAM ConveyorPulseClassicRemainsLowWhenDisabled
VAR
    BeltPulse : GEN_PULSE;
END_VAR

BeltPulse(ENQ := FALSE, PTH := T#500ms, PTL := T#500ms);

ASSERT_FALSE(IN := BeltPulse.Q);
END_TEST_PROGRAM

(* In simulated time, at 100 ms a cycle: enabled from the first cycle, the 500 ms generator starts
   low, goes high at 500 ms and low again at 1 s, so its output is TRUE in cycles 6 to 10 and 16 to
   17 and FALSE in the others; disabled from cycle 18 (1.7 s), in the middle of a pulse, it is FALSE
   at once and stays so. Catches a pulse of the wrong length and an output left on after the
   conveyor stops. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ConveyorPulseClassicRunsHalfASecondOnAndOff
VAR
    RunPulse : GEN_PULSE;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
RunPulse(ENQ := Cycle <= 17, PTH := T#500ms, PTL := T#500ms);
IF Cycle <= 17 THEN
    ASSERT_EQUAL(EXPECTED := (((Cycle - 1) / 5) MOD 2) = 1, ACTUAL := RunPulse.Q);
ELSE
    ASSERT_FALSE(IN := RunPulse.Q);
END_IF;
IF Cycle = 25 THEN
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
