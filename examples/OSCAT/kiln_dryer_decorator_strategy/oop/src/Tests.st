(* In simulated time, at the task's 100 ms: softwood at 20 % moisture, a step to 30 % in cycle 11,
   and one bad reading of 150 % in cycle 60. The filter decorator's Pt1Filter gives 20 % on its
   first call, so the heat is
   (20 - 12) * 3 = 24 %. From the step it moves a tenth of the way per scan: 30 - 10 * 0.9^10 =
   26.51 % in cycle 20, heat 43.54 %, and 30 - 10 * 0.9^49 = 29.94 % in cycle 59, heat 53.83 %.
   The bad reading in cycle 60 keeps that value, so the heat stays at 53.83 % with the quality 0,
   and the next reading is good again. Catches a dryer without its filter, and one that heats on
   a bad reading, which here would be 100 %. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM KilnDryerFiltersAndHoldsABadReading
VAR
    Dryer : KilnDryerController;
    Cycle : INT;
    Raw : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Dryer.Initialize();
END_IF;
IF Cycle < 11 THEN
    Raw := REAL#20.0;
ELSIF Cycle = 60 THEN
    Raw := REAL#150.0;
ELSE
    Raw := REAL#30.0;
END_IF;
Dryer.Update(ProductId := INT#1, RawMoisturePct := Raw);
IF Cycle = 1 THEN
    ASSERT_NEAR(EXPECTED := REAL#24.0, ACTUAL := Dryer.HeatCommand, DELTA := REAL#0.001);
ELSIF Cycle = 20 THEN
    ASSERT_NEAR(EXPECTED := REAL#26.51, ACTUAL := Dryer.ConditionedMoisture, DELTA := REAL#0.01);
    ASSERT_NEAR(EXPECTED := REAL#43.54, ACTUAL := Dryer.HeatCommand, DELTA := REAL#0.02);
ELSIF Cycle = 60 THEN
    ASSERT_NEAR(EXPECTED := REAL#53.83, ACTUAL := Dryer.HeatCommand, DELTA := REAL#0.02);
    ASSERT_EQUAL(EXPECTED := BYTE#0, ACTUAL := Dryer.MoistureQuality);
ELSIF Cycle = 61 THEN
    ASSERT_EQUAL(EXPECTED := BYTE#2, ACTUAL := Dryer.MoistureQuality);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* At 30 % moisture hardwood heats (30 - 8) * 2 = 44 % with the fans at 30 %, and softwood
   (30 - 12) * 3 = 54 % with the fans at 45 %; the profile follows the product from one call to
   the next. Catches the wrong profile's numbers. *)
TEST_PROGRAM KilnDryerSwitchesProfileWithTheProduct
VAR
    Dryer : KilnDryerController;
END_VAR

Dryer.Initialize();
Dryer.Update(ProductId := INT#2, RawMoisturePct := REAL#30.0);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Dryer.ActiveProfileId);
ASSERT_NEAR(EXPECTED := REAL#44.0, ACTUAL := Dryer.HeatCommand, DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#30.0, ACTUAL := Dryer.FanSpeed, DELTA := REAL#0.001);
Dryer.Update(ProductId := INT#1, RawMoisturePct := REAL#30.0);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Dryer.ActiveProfileId);
ASSERT_NEAR(EXPECTED := REAL#54.0, ACTUAL := Dryer.HeatCommand, DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#45.0, ACTUAL := Dryer.FanSpeed, DELTA := REAL#0.001);
END_TEST_PROGRAM

(* Decorator + strategy combined-flow test: drives a sequence of bad
   inputs (clamped) -> good inputs (passes through) -> profile switch
   on the same instance. Catches bugs where the decorator's quality
   flag stays bad after a clean reading, or where strategy selection
   doesn't re-evaluate when ProductId changes. *)
TEST_PROGRAM KilnDecoratorAndStrategyReevaluateAcrossScans
VAR
    Dryer : KilnDryerController;
END_VAR

Dryer.Initialize();

(* Bad input - quality clamped *)
Dryer.Update(ProductId := INT#1, RawMoisturePct := REAL#120.0);
ASSERT_EQUAL(EXPECTED := BYTE#0, ACTUAL := Dryer.MoistureQuality);

(* Recover - quality must report good *)
Dryer.Update(ProductId := INT#1, RawMoisturePct := REAL#22.0);
ASSERT_EQUAL(EXPECTED := BYTE#2, ACTUAL := Dryer.MoistureQuality);

(* Switch product (Strategy change) on recovered signal *)
Dryer.Update(ProductId := INT#2, RawMoisturePct := REAL#22.0);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Dryer.ActiveProfileId);

(* Switch back to product 1 - profile must follow *)
Dryer.Update(ProductId := INT#1, RawMoisturePct := REAL#22.0);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Dryer.ActiveProfileId);
END_TEST_PROGRAM

(* Strategy edge inputs: each strategy maps the moisture-vs-target
   curve to a heat command. Below target, heat is zero; above target,
   it grows linearly until the per-strategy ceiling. *)
TEST_PROGRAM KilnStrategiesRespectTargetAndCeilings
VAR
    Soft : SoftwoodStrategy;
    Hard : HardwoodStrategy;
END_VAR

(* Softwood target 12, gain 3, ceiling 100 *)
ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Soft.HeatCommand(MoisturePct := REAL#10.0), DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Soft.HeatCommand(MoisturePct := REAL#12.0), DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#15.0, ACTUAL := Soft.HeatCommand(MoisturePct := REAL#17.0), DELTA := REAL#0.001);
(* Saturation: above 12 + 100/3 = 45.33 the ceiling clips *)
ASSERT_NEAR(EXPECTED := REAL#100.0, ACTUAL := Soft.HeatCommand(MoisturePct := REAL#80.0), DELTA := REAL#0.001);

(* Hardwood target 8, gain 2, ceiling 80 *)
ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Hard.HeatCommand(MoisturePct := REAL#5.0), DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Hard.HeatCommand(MoisturePct := REAL#8.0), DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#10.0, ACTUAL := Hard.HeatCommand(MoisturePct := REAL#13.0), DELTA := REAL#0.001);
(* Hardwood ceiling: above 8 + 80/2 = 48 the ceiling clips *)
ASSERT_NEAR(EXPECTED := REAL#80.0, ACTUAL := Hard.HeatCommand(MoisturePct := REAL#60.0), DELTA := REAL#0.001);

(* Per-product fan speed *)
ASSERT_NEAR(EXPECTED := REAL#45.0, ACTUAL := Soft.FanSpeed(MoisturePct := REAL#20.0), DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#30.0, ACTUAL := Hard.FanSpeed(MoisturePct := REAL#20.0), DELTA := REAL#0.001);
END_TEST_PROGRAM

(* Decorator chain isolation: two RawMoistureInput sources can each
   feed an independent clamp without bleeding. The pattern requires
   one wrap per source; two wraps must be independent. *)
TEST_PROGRAM KilnDecoratorChainsAreIndependent
VAR
    SourceA : RawMoistureInput;
    SourceB : RawMoistureInput;
    ClampA : MoistureClampDecorator;
    ClampB : MoistureClampDecorator;
END_VAR

ClampA.Wrap(Source := SourceA);
ClampB.Wrap(Source := SourceB);

SourceA.SetRaw(MoisturePct := REAL#150.0);
SourceB.SetRaw(MoisturePct := REAL#22.0);
ClampA.Update();
ClampB.Update();

(* A is clamped, B is in range *)
ASSERT_NEAR(EXPECTED := REAL#100.0, ACTUAL := ClampA.Value, DELTA := REAL#0.001);
ASSERT_EQUAL(EXPECTED := BYTE#0, ACTUAL := ClampA.Quality);
ASSERT_NEAR(EXPECTED := REAL#22.0, ACTUAL := ClampB.Value, DELTA := REAL#0.001);
ASSERT_EQUAL(EXPECTED := BYTE#2, ACTUAL := ClampB.Quality);

(* Drive A back into range and B out: the flags must follow each
   independently *)
SourceA.SetRaw(MoisturePct := REAL#30.0);
SourceB.SetRaw(MoisturePct := REAL#-10.0);
ClampA.Update();
ClampB.Update();
ASSERT_EQUAL(EXPECTED := BYTE#2, ACTUAL := ClampA.Quality);
ASSERT_EQUAL(EXPECTED := BYTE#0, ACTUAL := ClampB.Quality);
ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := ClampB.Value, DELTA := REAL#0.001);
END_TEST_PROGRAM
