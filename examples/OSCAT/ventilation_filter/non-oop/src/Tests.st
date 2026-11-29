TEST_PROGRAM VentilationFilterClassicKeepsTwoFilterInstancesIndependent
VAR
    IntakeFilter : FT_PT1;
    ExhaustFilter : FT_PT1;
END_VAR

IntakeFilter(in := REAL#10.0, T := T#1s, K := REAL#1.0);
ExhaustFilter(in := REAL#10.0, T := T#1s, K := REAL#2.0);

ASSERT_NEAR(EXPECTED := REAL#10.0, ACTUAL := IntakeFilter.out, DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#20.0, ACTUAL := ExhaustFilter.out, DELTA := REAL#0.001);
END_TEST_PROGRAM

(* A step in simulated time, at the task's 100 ms: the raw airflow is 10 m3/s and steps to 12 in
   cycle 11. Each scan the filter moves a tenth of the way to its input (FT_PT1 with 0.1 s over its
   1 s), the first time in cycle 11 itself, so ten scans, one time constant, later, in cycle 20, it
   has covered 1 - 0.9^10 = 65.1 % of the step:
   10 + 2 * 0.651 = 11.30 m3/s for the intake and twice that, 22.60, for the exhaust with its gain
   of 2. Ten seconds after the step both have settled within 0.01. Catches a filter that passes the
   step at once, a time constant that is not used, and a gain applied to one filter only. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM VentilationFilterClassicFollowsAStepWithItsTimeConstant
VAR
    IntakeFilter : FT_PT1;
    ExhaustFilter : FT_PT1;
    Cycle : INT;
    RawAirflow : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle < 11 THEN
    RawAirflow := REAL#10.0;
ELSE
    RawAirflow := REAL#12.0;
END_IF;
IntakeFilter(in := RawAirflow, T := T#1s, K := REAL#1.0);
ExhaustFilter(in := RawAirflow, T := T#1s, K := REAL#2.0);
IF Cycle = 10 THEN
    ASSERT_NEAR(EXPECTED := REAL#10.0, ACTUAL := IntakeFilter.out, DELTA := REAL#0.001);
ELSIF Cycle = 20 THEN
    ASSERT_NEAR(EXPECTED := REAL#11.30, ACTUAL := IntakeFilter.out, DELTA := REAL#0.01);
    ASSERT_NEAR(EXPECTED := REAL#22.60, ACTUAL := ExhaustFilter.out, DELTA := REAL#0.02);
ELSIF Cycle = 111 THEN
    ASSERT_NEAR(EXPECTED := REAL#12.0, ACTUAL := IntakeFilter.out, DELTA := REAL#0.01);
    ASSERT_NEAR(EXPECTED := REAL#24.0, ACTUAL := ExhaustFilter.out, DELTA := REAL#0.01);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
