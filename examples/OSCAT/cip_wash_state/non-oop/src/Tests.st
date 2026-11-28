TEST_PROGRAM ClassicCipCaseAdvancesThroughSequence
VAR
    Cip : ClassicCipController;
END_VAR

Cip.Initialize();
ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Cip.Update(StartCommand := TRUE, StepComplete := FALSE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Cip.Update(StartCommand := FALSE, StepComplete := TRUE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := Cip.Update(StartCommand := FALSE, StepComplete := TRUE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
END_TEST_PROGRAM

TEST_PROGRAM ClassicCipWashesAgainAndWaitsForAnAcknowledgeAfterAnAbort
(* A wash runs pre-rinse (10), caustic at 75 °C (20), intermediate rinse (30), acid (40) and final
   rinse (50) to Done (100) once the conductivity is below 50 uS; a new start then begins the next
   wash, and the second completion counts 2. A loss of flow aborts (90); the abort holds through a
   start until the operator acknowledges it, which returns the controller to Idle (0) and clears
   the alarm. *)
VAR
    Cip : ClassicCipController;
END_VAR

Cip.Initialize();
ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Cip.Update(StartCommand := TRUE, StepComplete := FALSE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Cip.Update(StartCommand := FALSE, StepComplete := TRUE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := Cip.Update(StartCommand := FALSE, StepComplete := TRUE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := INT#40, ACTUAL := Cip.Update(StartCommand := FALSE, StepComplete := TRUE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := INT#50, ACTUAL := Cip.Update(StartCommand := FALSE, StepComplete := TRUE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := INT#100, ACTUAL := Cip.Update(StartCommand := FALSE, StepComplete := FALSE, ConductivityUs := REAL#20.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := DWORD#1, ACTUAL := Cip.CycleCount);
ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Cip.Update(StartCommand := TRUE, StepComplete := FALSE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Cip.Update(StartCommand := FALSE, StepComplete := TRUE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := Cip.Update(StartCommand := FALSE, StepComplete := TRUE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := INT#40, ACTUAL := Cip.Update(StartCommand := FALSE, StepComplete := TRUE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := INT#50, ACTUAL := Cip.Update(StartCommand := FALSE, StepComplete := TRUE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := INT#100, ACTUAL := Cip.Update(StartCommand := FALSE, StepComplete := FALSE, ConductivityUs := REAL#20.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := DWORD#2, ACTUAL := Cip.CycleCount);
ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Cip.Update(StartCommand := TRUE, StepComplete := FALSE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Cip.Update(StartCommand := FALSE, StepComplete := FALSE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := FALSE, EStopHealthy := TRUE));
ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Cip.Update(StartCommand := TRUE, StepComplete := FALSE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
ASSERT_TRUE(IN := Cip.Aborted);
Cip.Acknowledge();
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Cip.CurrentStateId);
ASSERT_FALSE(IN := Cip.Aborted);
ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Cip.Update(StartCommand := TRUE, StepComplete := FALSE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE));
END_TEST_PROGRAM
