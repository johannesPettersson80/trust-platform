TEST_PROGRAM BackwashTemplateUsesMediaSpecificHooks
VAR
    Sand : SandFilterBackwash;
    Carbon : CarbonFilterBackwash;
    SandResult : BackwashResult;
    CarbonResult : BackwashResult;
END_VAR

Sand.Initialize();
Carbon.Initialize();
SandResult := Sand.RunTemplate(ElapsedSeconds := INT#360, TurbidityNtu := REAL#1.5, FlowOk := TRUE);
CarbonResult := Carbon.RunTemplate(ElapsedSeconds := INT#360, TurbidityNtu := REAL#1.5, FlowOk := TRUE);
ASSERT_TRUE(IN := SandResult.ReadyForService);
ASSERT_FALSE(IN := CarbonResult.ReadyForService);
ASSERT_EQUAL(EXPECTED := INT#420, ACTUAL := CarbonResult.RequiredSeconds);
END_TEST_PROGRAM

(* Template progression test: drives the same media filter through
   under-time, on-time, and turbidity-fail conditions. Catches bugs
   where the template's hook results cache from a prior run-through. *)
TEST_PROGRAM BackwashTemplateRunsRepeatedlyOnSameInstance
VAR
    Sand : SandFilterBackwash;
    Result1 : BackwashResult;
    Result2 : BackwashResult;
    Result3 : BackwashResult;
END_VAR

Sand.Initialize();

(* Below required time -> not ready *)
Result1 := Sand.RunTemplate(ElapsedSeconds := INT#100, TurbidityNtu := REAL#1.5, FlowOk := TRUE);
ASSERT_FALSE(IN := Result1.ReadyForService);

(* Past required time + acceptable turbidity -> ready *)
Result2 := Sand.RunTemplate(ElapsedSeconds := INT#360, TurbidityNtu := REAL#1.5, FlowOk := TRUE);
ASSERT_TRUE(IN := Result2.ReadyForService);

(* Past time but turbidity too high -> not ready (rinse limit failed) *)
Result3 := Sand.RunTemplate(ElapsedSeconds := INT#360, TurbidityNtu := REAL#5.0, FlowOk := TRUE);
ASSERT_FALSE(IN := Result3.ReadyForService);
END_TEST_PROGRAM

(* Step boundary regression: each step transition must occur at the
   exact documented elapsed-time boundary. The ladder uses < (not <=)
   in two places, so 60 is past drain and 300 is past backwash for
   sand. *)
TEST_PROGRAM BackwashStepBoundariesAreExact
VAR
    Sand : SandFilterBackwash;
    Result : BackwashResult;
END_VAR

Sand.Initialize();

(* Just before drain ends: step = 10 *)
Result := Sand.RunTemplate(ElapsedSeconds := INT#59, TurbidityNtu := REAL#1.0, FlowOk := TRUE);
ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Result.LastStep);
(* Exactly at the drain boundary (60): step = 20 (backwash) *)
Result := Sand.RunTemplate(ElapsedSeconds := INT#60, TurbidityNtu := REAL#1.0, FlowOk := TRUE);
ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Result.LastStep);
(* Just before backwash ends: step = 20 *)
Result := Sand.RunTemplate(ElapsedSeconds := INT#299, TurbidityNtu := REAL#1.0, FlowOk := TRUE);
ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Result.LastStep);
(* Exactly at backwash boundary (300): step = 100 (ready, since turbidity is good) *)
Result := Sand.RunTemplate(ElapsedSeconds := INT#300, TurbidityNtu := REAL#1.0, FlowOk := TRUE);
ASSERT_EQUAL(EXPECTED := INT#100, ACTUAL := Result.LastStep);
ASSERT_TRUE(IN := Result.ReadyForService);
END_TEST_PROGRAM

(* Flow loss is the highest-priority alarm: it overrides all other
   step decisions, regardless of elapsed time or turbidity. *)
TEST_PROGRAM BackwashFlowLossOverridesAllOtherSteps
VAR
    Sand : SandFilterBackwash;
    Result : BackwashResult;
END_VAR

Sand.Initialize();

(* Even if everything is perfect for ready-for-service, FlowOk = FALSE alarms *)
Result := Sand.RunTemplate(ElapsedSeconds := INT#600, TurbidityNtu := REAL#0.5, FlowOk := FALSE);
ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Result.LastStep);
ASSERT_FALSE(IN := Result.ReadyForService);

(* During drain phase too *)
Result := Sand.RunTemplate(ElapsedSeconds := INT#10, TurbidityNtu := REAL#10.0, FlowOk := FALSE);
ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Result.LastStep);
END_TEST_PROGRAM

(* Per-media isolation: SandFilterBackwash and CarbonFilterBackwash
   instances must not share any state. The template hook overrides
   bind per-instance. *)
TEST_PROGRAM BackwashSandAndCarbonAreIsolated
VAR
    Sand : SandFilterBackwash;
    Carbon : CarbonFilterBackwash;
    SandResult : BackwashResult;
    CarbonResult : BackwashResult;
END_VAR

Sand.Initialize();
Carbon.Initialize();

(* Same elapsed time and turbidity hit different verdicts because
   the hook values differ *)
SandResult := Sand.RunTemplate(ElapsedSeconds := INT#360, TurbidityNtu := REAL#1.5, FlowOk := TRUE);
CarbonResult := Carbon.RunTemplate(ElapsedSeconds := INT#360, TurbidityNtu := REAL#1.5, FlowOk := TRUE);

(* Sand: needs 300s, has 360s, turbidity 1.5 < 2.0 limit -> ready *)
ASSERT_EQUAL(EXPECTED := INT#100, ACTUAL := SandResult.LastStep);
ASSERT_EQUAL(EXPECTED := INT#300, ACTUAL := SandResult.RequiredSeconds);
(* Carbon: needs 420s, has 360s -> still backwashing *)
ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := CarbonResult.LastStep);
ASSERT_EQUAL(EXPECTED := INT#420, ACTUAL := CarbonResult.RequiredSeconds);
END_TEST_PROGRAM

(* A sand filter's backwash through the controller, in simulated time at the task's 100 ms: the start
   comes in cycle 2, the flow is good, and the turbidity is 6 NTU until 330 s of the sequence, then
   1 NTU. The controller drains until 60 s (step 10, cycle 300), backwashes until 300 s (step 20,
   cycle 1000) and rinses (step 30, cycle 3100). Its filter, 0.1 s over 5 s, moves 2 % of the way
   to 1 NTU per scan from cycle 3302: 1 + 5 * 0.98^79 = 2.01 NTU in cycle 3380, still rinsing, and
   1 + 5 * 0.98^80 = 1.99 in cycle 3381, below the 2 NTU limit, ready for service. Catches a
   controller without its own clock and a rinse that ends on the raw turbidity, 80 scans early. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM BackwashControllerRunsASandFilterThroughItsSteps
VAR
    Backwash : BackwashController;
    Cycle : INT;
    Turbidity : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Backwash.Initialize();
END_IF;
IF Cycle < 3302 THEN
    Turbidity := REAL#6.0;
ELSE
    Turbidity := REAL#1.0;
END_IF;
Backwash.Update(FilterType := INT#1, StartBackwash := Cycle = 2, TurbidityNtu := Turbidity, FlowOk := TRUE);
IF Cycle = 300 THEN
    ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Backwash.LastStep);
ELSIF Cycle = 1000 THEN
    ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Backwash.LastStep);
    ASSERT_EQUAL(EXPECTED := INT#300, ACTUAL := Backwash.LastRequiredSeconds);
ELSIF Cycle = 3100 OR Cycle = 3380 THEN
    ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := Backwash.LastStep);
ELSIF Cycle = 3381 THEN
    ASSERT_EQUAL(EXPECTED := INT#100, ACTUAL := Backwash.LastStep);
    ASSERT_TRUE(IN := Backwash.ReadyForService);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* A carbon filter's backwash takes longer and rinses to a stricter limit: at 360 s of the sequence
   (cycle 3602) it is still backwashing where sand would rinse, at 430 s it rinses, and with the
   turbidity at 0.4 NTU from 450 s (cycle 4502) its filter reaches 0.4 + 5.6 * 0.98^110 = 1.007 NTU
   in cycle 4611, above the 1 NTU limit, and 0.4 + 5.6 * 0.98^111 = 0.995 in cycle 4612, ready.
   Catches the controller running the carbon filter on sand's template. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM BackwashControllerRunsACarbonFilterLonger
VAR
    Backwash : BackwashController;
    Cycle : INT;
    Turbidity : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Backwash.Initialize();
END_IF;
IF Cycle < 4502 THEN
    Turbidity := REAL#6.0;
ELSE
    Turbidity := REAL#0.4;
END_IF;
Backwash.Update(FilterType := INT#2, StartBackwash := Cycle = 2, TurbidityNtu := Turbidity, FlowOk := TRUE);
IF Cycle = 3602 THEN
    ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Backwash.LastStep);
    ASSERT_EQUAL(EXPECTED := INT#420, ACTUAL := Backwash.LastRequiredSeconds);
ELSIF Cycle = 4302 OR Cycle = 4611 THEN
    ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := Backwash.LastStep);
ELSIF Cycle = 4612 THEN
    ASSERT_EQUAL(EXPECTED := INT#100, ACTUAL := Backwash.LastStep);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* A loss of flow during the backwash, in cycle 1000, stops the sequence in a fault (step 90); the
   fault holds when the flow comes back in cycle 1100, and the next start, in cycle 1200, begins
   again with the drain. Catches a fault that clears itself and a restart that takes up the old
   time. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM BackwashControllerStopsOnALossOfFlow
VAR
    Backwash : BackwashController;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Backwash.Initialize();
END_IF;
Backwash.Update(FilterType := INT#1, StartBackwash := Cycle = 2 OR Cycle = 1200, TurbidityNtu := REAL#6.0,
                FlowOk := Cycle < 1000 OR Cycle >= 1100);
IF Cycle = 1000 OR Cycle = 1150 THEN
    ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Backwash.LastStep);
    ASSERT_FALSE(IN := Backwash.ReadyForService);
ELSIF Cycle = 1210 THEN
    ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Backwash.LastStep);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Carbon filter rinse threshold is stricter (1.0 NTU vs 2.0 NTU). A
   turbidity reading that passes for sand must fail for carbon. *)
TEST_PROGRAM BackwashCarbonRinseLimitIsStricter
VAR
    Sand : SandFilterBackwash;
    Carbon : CarbonFilterBackwash;
    SandResult : BackwashResult;
    CarbonResult : BackwashResult;
END_VAR

Sand.Initialize();
Carbon.Initialize();

(* Both past required time, turbidity = 1.5 (between sand 2.0 and carbon 1.0) *)
SandResult := Sand.RunTemplate(ElapsedSeconds := INT#600, TurbidityNtu := REAL#1.5, FlowOk := TRUE);
CarbonResult := Carbon.RunTemplate(ElapsedSeconds := INT#600, TurbidityNtu := REAL#1.5, FlowOk := TRUE);

ASSERT_EQUAL(EXPECTED := INT#100, ACTUAL := SandResult.LastStep);
ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := CarbonResult.LastStep);
END_TEST_PROGRAM
