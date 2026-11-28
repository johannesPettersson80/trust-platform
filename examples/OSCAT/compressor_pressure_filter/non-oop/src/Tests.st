TEST_PROGRAM CompressorPressureFilterClassicFiltersBeforeAlarm
VAR
    PressureFilter : FT_PT1;
    PressureAlarm : HYST;
END_VAR

PressureFilter(in := REAL#11.0, T := T#1s, K := REAL#1.0);
PressureAlarm(In := PressureFilter.out, HIGH_LIMIT := REAL#10.0, LOW_LIMIT := REAL#4.0);

ASSERT_NEAR(EXPECTED := REAL#11.0, ACTUAL := PressureFilter.out, DELTA := REAL#0.001);
ASSERT_TRUE(IN := PressureAlarm.Q);
END_TEST_PROGRAM

(* The classic blocks against the same piston pulses, 7 and 11 bar in turn every 100 ms in
   simulated time: FT_PT1 with 1 s settles between about 8.9 and 9.1 bar, and HYST stays off in
   every cycle. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM CompressorPressureFilterClassicKeepsThePulsesFromTheAlarm
VAR
    PulseFilter : FT_PT1;
    PulseAlarm : HYST;
    Cycle : INT;
    Raw : REAL;
END_VAR

Cycle := Cycle + 1;
IF (Cycle MOD 2) = 1 THEN
    Raw := REAL#7.0;
ELSE
    Raw := REAL#11.0;
END_IF;
PulseFilter(in := Raw, T := T#1s, K := REAL#1.0);
PulseAlarm(In := PulseFilter.out, HIGH_LIMIT := REAL#10.0, LOW_LIMIT := REAL#4.0);
ASSERT_FALSE(IN := PulseAlarm.Q);
IF Cycle = 100 THEN
    ASSERT_TRUE(IN := ABS(PulseFilter.out - REAL#9.0) < REAL#0.3);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
