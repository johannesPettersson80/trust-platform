(* In simulated time, at the task's 50 ms, with the start held on: a vial arrives in cycle 2 and is
   primed; it fills from cycle 3, the fill is done in cycle 30, and after the scale's 300 ms, in
   cycle 37, its 10.0 g is inside the window: complete. It stays there, start or not, until it
   leaves in cycle 50. A second vial arrives in cycle 60, fills from cycle 61, is done in cycle 80,
   and its 9.5 g is outside the window in cycle 87: rejected, with the gate open until it leaves in
   cycle 110. Worked out by hand from the filler's rules. Catches a vial filled twice, a weight
   taken before the scale settles, and a reject gate that closes before the vial is out. *)
{attribute 'test_cycle' := 'T#50ms'}
TEST_PROGRAM FillerFillsEachVialOnce
VAR
    Builder : FillRecipeBuilder;
    Filler : FillingController;
    Cycle : INT;
    Weight : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Filler.Initialize();
    Filler.LoadRecipe(Recipe := Builder.SetVolume(VolumeMl := REAL#10.0).SetPumpSpeed(PumpSpeedPct := REAL#45.0).SetWeightWindow(LowWeightG := REAL#9.8, HighWeightG := REAL#10.2).Build());
END_IF;
IF Cycle < 60 THEN
    Weight := REAL#10.0;
ELSE
    Weight := REAL#9.5;
END_IF;
Filler.Update(StartCommand := TRUE, VialPresent := (Cycle >= 2 AND Cycle < 50) OR (Cycle >= 60 AND Cycle < 110),
       FillDone := (Cycle >= 30 AND Cycle < 50) OR (Cycle >= 80 AND Cycle < 110), WeightG := Weight);
IF Cycle = 2 THEN
    ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Filler.CurrentStateId);
ELSIF Cycle = 3 OR Cycle = 29 THEN
    ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Filler.CurrentStateId);
    ASSERT_TRUE(IN := (Filler.CurrentStateId = INT#20));
ELSIF Cycle = 36 THEN
    ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := Filler.CurrentStateId);
ELSIF Cycle = 37 OR Cycle = 45 THEN
    ASSERT_EQUAL(EXPECTED := INT#100, ACTUAL := Filler.CurrentStateId);
ELSIF Cycle = 50 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Filler.CurrentStateId);
ELSIF Cycle = 87 OR Cycle = 109 THEN
    ASSERT_EQUAL(EXPECTED := INT#40, ACTUAL := Filler.CurrentStateId);
    ASSERT_TRUE(IN := (Filler.CurrentStateId = INT#40));
ELSIF Cycle = 110 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Filler.CurrentStateId);
    ASSERT_EQUAL(EXPECTED := DWORD#1, ACTUAL := Filler.CompleteCount);
    ASSERT_EQUAL(EXPECTED := DWORD#1, ACTUAL := Filler.RejectCount);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* A vial whose fill never reports done: the pump runs from cycle 3, and when the fill has run for
   5 s, in cycle 104, the filler stops the pump in a fault. A reset in cycle 120 returns it to idle,
   and the same vial, still there, is not filled again. Catches a pump that runs on without end. *)
{attribute 'test_cycle' := 'T#50ms'}
TEST_PROGRAM FillerFaultsWhenAFillTakesTooLong
VAR
    Builder : FillRecipeBuilder;
    Filler : FillingController;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Filler.Initialize();
    Filler.LoadRecipe(Recipe := Builder.SetVolume(VolumeMl := REAL#10.0).SetPumpSpeed(PumpSpeedPct := REAL#45.0).SetWeightWindow(LowWeightG := REAL#9.8, HighWeightG := REAL#10.2).Build());
END_IF;
Filler.Update(StartCommand := TRUE, VialPresent := Cycle >= 2, FillDone := FALSE, WeightG := REAL#0.0, ResetCommand := Cycle = 120);
IF Cycle = 103 THEN
    ASSERT_TRUE(IN := (Filler.CurrentStateId = INT#20));
ELSIF Cycle = 104 THEN
    ASSERT_TRUE(IN := (Filler.CurrentStateId = INT#90));
    ASSERT_FALSE(IN := (Filler.CurrentStateId = INT#20));
ELSIF Cycle = 120 OR Cycle = 130 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Filler.CurrentStateId);
    IF Cycle = 130 THEN
        TEST_FINISHED();
    END_IF;
END_IF;
END_TEST_PROGRAM

TEST_PROGRAM FillRecipeBuilderRejectsInvalidRecipe
VAR
    Builder : FillRecipeBuilder;
    Recipe : FillRecipe;
END_VAR

Recipe := Builder.SetVolume(VolumeMl := REAL#0.0).SetPumpSpeed(PumpSpeedPct := REAL#50.0).SetWeightWindow(LowWeightG := REAL#9.8, HighWeightG := REAL#10.2).Build();
ASSERT_FALSE(IN := Recipe.Valid);
END_TEST_PROGRAM

(* Builder boundary tests: each validation rule trips correctly.
   Volume must be in (0, 100], pump speed in (0, 100], window
   non-empty (High > Low). *)
TEST_PROGRAM FillRecipeBuilderBoundaryValidation
VAR
    Builder : FillRecipeBuilder;
    Recipe : FillRecipe;
END_VAR

(* Volume too high - invalid *)
Builder.Reset();
Recipe := Builder.SetVolume(VolumeMl := REAL#150.0).SetPumpSpeed(PumpSpeedPct := REAL#50.0).SetWeightWindow(LowWeightG := REAL#9.8, HighWeightG := REAL#10.2).Build();
ASSERT_FALSE(IN := Recipe.Valid);

(* Pump speed too high - invalid *)
Builder.Reset();
Recipe := Builder.SetVolume(VolumeMl := REAL#10.0).SetPumpSpeed(PumpSpeedPct := REAL#120.0).SetWeightWindow(LowWeightG := REAL#9.8, HighWeightG := REAL#10.2).Build();
ASSERT_FALSE(IN := Recipe.Valid);

(* Weight window inverted - invalid *)
Builder.Reset();
Recipe := Builder.SetVolume(VolumeMl := REAL#10.0).SetPumpSpeed(PumpSpeedPct := REAL#50.0).SetWeightWindow(LowWeightG := REAL#10.2, HighWeightG := REAL#9.8).Build();
ASSERT_FALSE(IN := Recipe.Valid);

(* Boundary upper edges: VolumeMl = 100, PumpSpeedPct = 100 are valid *)
Builder.Reset();
Recipe := Builder.SetVolume(VolumeMl := REAL#100.0).SetPumpSpeed(PumpSpeedPct := REAL#100.0).SetWeightWindow(LowWeightG := REAL#99.0, HighWeightG := REAL#101.0).Build();
ASSERT_TRUE(IN := Recipe.Valid);

(* Boundary zero: pump speed = 0 is invalid *)
Builder.Reset();
Recipe := Builder.SetVolume(VolumeMl := REAL#10.0).SetPumpSpeed(PumpSpeedPct := REAL#0.0).SetWeightWindow(LowWeightG := REAL#9.8, HighWeightG := REAL#10.2).Build();
ASSERT_FALSE(IN := Recipe.Valid);
END_TEST_PROGRAM

(* Recipe gating: Filler must refuse to leave Idle when the loaded
   recipe is invalid, regardless of StartCommand or VialPresent. *)
TEST_PROGRAM FillerHoldsAtIdleWhenRecipeInvalid
VAR
    Builder : FillRecipeBuilder;
    Recipe : FillRecipe;
    Filler : FillingController;
END_VAR

(* Build an invalid recipe (volume = 0) *)
Recipe := Builder.SetVolume(VolumeMl := REAL#0.0).SetPumpSpeed(PumpSpeedPct := REAL#45.0).SetWeightWindow(LowWeightG := REAL#9.8, HighWeightG := REAL#10.2).Build();
Filler.Initialize();
Filler.LoadRecipe(Recipe := Recipe);
ASSERT_FALSE(IN := Filler.RecipeValid);

(* All inputs healthy but recipe invalid: must hold at Idle *)
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Filler.Update(StartCommand := TRUE, VialPresent := TRUE, FillDone := FALSE, WeightG := REAL#0.0));
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Filler.Update(StartCommand := TRUE, VialPresent := TRUE, FillDone := TRUE, WeightG := REAL#10.0));

(* Reload with a valid recipe: now starts on next StartCommand *)
Recipe := Builder.SetVolume(VolumeMl := REAL#10.0).SetPumpSpeed(PumpSpeedPct := REAL#45.0).SetWeightWindow(LowWeightG := REAL#9.8, HighWeightG := REAL#10.2).Build();
Filler.LoadRecipe(Recipe := Recipe);
ASSERT_TRUE(IN := Filler.RecipeValid);
ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Filler.Update(StartCommand := TRUE, VialPresent := TRUE, FillDone := FALSE, WeightG := REAL#0.0));
END_TEST_PROGRAM

(* Builder reuse: after Build, calling Reset gives a fresh recipe
   without leaking the previous values. *)
TEST_PROGRAM FillRecipeBuilderResetClearsState
VAR
    Builder : FillRecipeBuilder;
    Recipe1 : FillRecipe;
    Recipe2 : FillRecipe;
END_VAR

Recipe1 := Builder.SetVolume(VolumeMl := REAL#10.0).SetPumpSpeed(PumpSpeedPct := REAL#45.0).SetWeightWindow(LowWeightG := REAL#9.8, HighWeightG := REAL#10.2).Build();
ASSERT_TRUE(IN := Recipe1.Valid);

(* Reset wipes the internal recipe; Build without setters yields
   invalid (volume = 0, pump = 0) *)
Builder.Reset();
Recipe2 := Builder.Build();
ASSERT_FALSE(IN := Recipe2.Valid);
ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Recipe2.VolumeMl, DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Recipe2.PumpSpeedPct, DELTA := REAL#0.001);

(* Original recipe1 is unchanged - the builder returned a copy *)
ASSERT_TRUE(IN := Recipe1.Valid);
ASSERT_NEAR(EXPECTED := REAL#10.0, ACTUAL := Recipe1.VolumeMl, DELTA := REAL#0.001);
END_TEST_PROGRAM

(* Each state on its own answers which state comes next, from its inputs alone: idle starts only on
   a new vial; the fill faults after 5 s without done; the weight is judged only after 300 ms; reject
   and complete hold while the vial is there, start or not; the fault holds until a reset. Catches a
   state that fills the same vial again, judges a weight early, or forgets the timeout. *)
TEST_PROGRAM FillingStatesAreStatelessOracles
VAR
    Idle : IdleFillState;
    Prime : PrimeFillState;
    Fill : FillState;
    CheckWeight : CheckWeightState;
    Reject : RejectState;
    Complete : CompleteState;
    Fault : FaultFillState;
    Recipe : FillRecipe;
END_VAR

Recipe.VolumeMl := REAL#10.0;
Recipe.PumpSpeedPct := REAL#45.0;
Recipe.LowWeightG := REAL#9.8;
Recipe.HighWeightG := REAL#10.2;
Recipe.Valid := TRUE;
ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Idle.OnExecute(StartCommand := TRUE, VialPresent := TRUE, NewVial := TRUE, Recipe := Recipe));
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Idle.OnExecute(StartCommand := TRUE, VialPresent := TRUE, NewVial := FALSE, Recipe := Recipe));
ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Prime.OnExecute(Recipe := Recipe));
ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Fill.OnExecute(TimeInState := T#4950ms, Recipe := Recipe));
ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Fill.OnExecute(TimeInState := T#5s, Recipe := Recipe));
ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := Fill.OnExecute(FillDone := TRUE, TimeInState := T#1s, Recipe := Recipe));
ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := CheckWeight.OnExecute(WeightG := REAL#10.0, TimeInState := T#250ms, Recipe := Recipe));
ASSERT_EQUAL(EXPECTED := INT#100, ACTUAL := CheckWeight.OnExecute(WeightG := REAL#10.0, TimeInState := T#300ms, Recipe := Recipe));
ASSERT_EQUAL(EXPECTED := INT#40, ACTUAL := CheckWeight.OnExecute(WeightG := REAL#10.3, TimeInState := T#300ms, Recipe := Recipe));
ASSERT_EQUAL(EXPECTED := INT#40, ACTUAL := Reject.OnExecute(StartCommand := TRUE, VialPresent := TRUE, NewVial := TRUE, Recipe := Recipe));
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Reject.OnExecute(VialPresent := FALSE, Recipe := Recipe));
ASSERT_EQUAL(EXPECTED := INT#100, ACTUAL := Complete.OnExecute(StartCommand := TRUE, VialPresent := TRUE, NewVial := TRUE, Recipe := Recipe));
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Complete.OnExecute(VialPresent := FALSE, Recipe := Recipe));
ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Fault.OnExecute(Recipe := Recipe));
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Fault.OnExecute(ResetCommand := TRUE, Recipe := Recipe));
END_TEST_PROGRAM
