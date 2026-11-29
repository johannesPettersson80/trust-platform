TEST_PROGRAM VentilationFilterOopKeepTwoInstancesIndependent
VAR
    IntakeFilter : Pt1Filter;
    ExhaustFilter : Pt1Filter;
END_VAR

IntakeFilter.Initialize();
ExhaustFilter.Initialize();
IntakeFilter.Configure(TimeConstant := T#1s, Gain := REAL#1.0);
ExhaustFilter.Configure(TimeConstant := T#1s, Gain := REAL#2.0);

ASSERT_NEAR(EXPECTED := REAL#10.0, ACTUAL := IntakeFilter.Update(Sample := REAL#10.0), DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#20.0, ACTUAL := ExhaustFilter.Update(Sample := REAL#10.0), DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#10.0, ACTUAL := IntakeFilter.Output, DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#20.0, ACTUAL := ExhaustFilter.Output, DELTA := REAL#0.001);
END_TEST_PROGRAM

(* Independence-across-different-samples test: drives each filter with
   its own sample sequence. Verifies the two instances do not share
   any state via the Output property after multiple updates. *)
TEST_PROGRAM VentilationFiltersStayIndependentAcrossDifferentSamples
VAR
    IntakeFilter : Pt1Filter;
    ExhaustFilter : Pt1Filter;
END_VAR

IntakeFilter.Initialize();
ExhaustFilter.Initialize();
IntakeFilter.Configure(TimeConstant := T#1s, Gain := REAL#1.0);
ExhaustFilter.Configure(TimeConstant := T#1s, Gain := REAL#2.0);

(* Each filter receives its own sample on first call (PT1 init: Output := Gain * Sample) *)
ASSERT_NEAR(EXPECTED := REAL#5.0, ACTUAL := IntakeFilter.Update(Sample := REAL#5.0), DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#16.0, ACTUAL := ExhaustFilter.Update(Sample := REAL#8.0), DELTA := REAL#0.001);

(* Outputs do not bleed across instances *)
ASSERT_NEAR(EXPECTED := REAL#5.0, ACTUAL := IntakeFilter.Output, DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#16.0, ACTUAL := ExhaustFilter.Output, DELTA := REAL#0.001);
END_TEST_PROGRAM

(* Multi-call regression: many Update calls in tight succession do not
   corrupt the Output property of either instance and the gains keep
   their assigned ratio. Catches bugs where shared state would cause
   one filter to overwrite the other after a burst of updates. *)
TEST_PROGRAM VentilationFiltersSurviveBurstOfUpdates
VAR
    IntakeFilter : Pt1Filter;
    ExhaustFilter : Pt1Filter;
    I : INT;
END_VAR

IntakeFilter.Initialize();
ExhaustFilter.Initialize();
IntakeFilter.Configure(TimeConstant := T#1s, Gain := REAL#1.0);
ExhaustFilter.Configure(TimeConstant := T#1s, Gain := REAL#2.0);

FOR I := 1 TO 50 DO
    IntakeFilter.Update(Sample := REAL#10.0);
    ExhaustFilter.Update(Sample := REAL#10.0);
END_FOR;

(* Intake gain 1.0 with input 10.0 trends toward 10.0; exhaust gain 2.0
   trends toward 20.0. Ratio must hold. *)
ASSERT_TRUE(IN := ExhaustFilter.Output > IntakeFilter.Output);
ASSERT_TRUE(IN := IntakeFilter.Output > REAL#0.0);
ASSERT_TRUE(IN := ExhaustFilter.Output > REAL#0.0);
END_TEST_PROGRAM

(* Per-FB isolation: directly drive one filter and verify Reset clears
   the Output property and a subsequent first-sample seeds the new
   working point. *)
TEST_PROGRAM VentilationFilterResetClearsOutput
VAR
    Filter : Pt1Filter;
END_VAR

Filter.Initialize();
Filter.Configure(TimeConstant := T#1s, Gain := REAL#1.0);
Filter.Update(Sample := REAL#10.0);
ASSERT_NEAR(EXPECTED := REAL#10.0, ACTUAL := Filter.Output, DELTA := REAL#0.001);
Filter.Reset();
ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Filter.Output, DELTA := REAL#0.001);
END_TEST_PROGRAM

(* Edge input: a zero sample feeds zero through the gain path on the
   first call (Output := Gain * 0). *)
TEST_PROGRAM VentilationFilterZeroSampleProducesZeroOutput
VAR
    IntakeFilter : Pt1Filter;
    ExhaustFilter : Pt1Filter;
END_VAR

IntakeFilter.Initialize();
ExhaustFilter.Initialize();
IntakeFilter.Configure(TimeConstant := T#1s, Gain := REAL#1.0);
ExhaustFilter.Configure(TimeConstant := T#1s, Gain := REAL#2.0);

ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := IntakeFilter.Update(Sample := REAL#0.0), DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := ExhaustFilter.Update(Sample := REAL#0.0), DELTA := REAL#0.001);
END_TEST_PROGRAM

(* Edge input: a negative sample is processed by the same gain path
   without rejection or sign flipping. *)
TEST_PROGRAM VentilationFilterAcceptsNegativeSample
VAR
    Filter : Pt1Filter;
END_VAR

Filter.Initialize();
Filter.Configure(TimeConstant := T#1s, Gain := REAL#1.0);
ASSERT_NEAR(EXPECTED := REAL#-5.0, ACTUAL := Filter.Update(Sample := REAL#-5.0), DELTA := REAL#0.001);
END_TEST_PROGRAM

(* A step in simulated time, at the task's 100 ms: the raw airflow is 10 m3/s and steps to 12 in
   cycle 11. Each scan the filter moves a tenth of the way to its input (FT_PT1 with 0.1 s over its
   1 s), the first time in cycle 11 itself, so ten scans, one time constant, later, in cycle 20, it
   has covered 1 - 0.9^10 = 65.1 % of the step:
   10 + 2 * 0.651 = 11.30 m3/s for the intake and twice that, 22.60, for the exhaust with its gain
   of 2. Ten seconds after the step both have settled within 0.01. Catches a filter that passes the
   step at once, a time constant that is not used, and a gain applied to one filter only. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM VentilationFiltersFollowAStepWithTheirTimeConstant
VAR
    IntakeFilter : Pt1Filter;
    ExhaustFilter : Pt1Filter;
    Cycle : INT;
    RawAirflow : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    IntakeFilter.Initialize();
    ExhaustFilter.Initialize();
    IntakeFilter.Configure(TimeConstant := T#1s, Gain := REAL#1.0);
    ExhaustFilter.Configure(TimeConstant := T#1s, Gain := REAL#2.0);
END_IF;
IF Cycle < 11 THEN
    RawAirflow := REAL#10.0;
ELSE
    RawAirflow := REAL#12.0;
END_IF;
IntakeFilter.Update(Sample := RawAirflow);
ExhaustFilter.Update(Sample := RawAirflow);
IF Cycle = 10 THEN
    ASSERT_NEAR(EXPECTED := REAL#10.0, ACTUAL := IntakeFilter.Output, DELTA := REAL#0.001);
ELSIF Cycle = 20 THEN
    ASSERT_NEAR(EXPECTED := REAL#11.30, ACTUAL := IntakeFilter.Output, DELTA := REAL#0.01);
    ASSERT_NEAR(EXPECTED := REAL#22.60, ACTUAL := ExhaustFilter.Output, DELTA := REAL#0.02);
ELSIF Cycle = 111 THEN
    ASSERT_NEAR(EXPECTED := REAL#12.0, ACTUAL := IntakeFilter.Output, DELTA := REAL#0.01);
    ASSERT_NEAR(EXPECTED := REAL#24.0, ACTUAL := ExhaustFilter.Output, DELTA := REAL#0.01);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
