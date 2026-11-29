(* In simulated time, at the task's 100 ms, with a reactor that the test plays: the product warms by
   0.02 K/s for each percent of steam, cools by 0.03 K/s for each percent of cooling, and loses 1 % a
   second of its excess over the 20 °C room. Recipe 1, acid: start is pressed in cycle 5 and the batch
   waits in step 110 until the pH falls below 6.8 in cycle 20; it heats at full steam, step 120, until
   54 °C in cycle 207; it holds 55 °C for 20 s, step 130, until cycle 408; it holds on in step 140 until
   the sample is released in cycle 500; it cools at full cooling, step 150, until 40 °C in cycle 546,
   when the batch is complete; and start off in cycle 600 returns it to idle. The agitator runs at
   60 % through the batch. Cycles from a simulation of the same scan. Catches a batch that never heats,
   cools or stirs, a hold that the program does not time, and a batch that goes on while its pH or
   its sample is not right, all as this example had them. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ReactorRunsAnAcidBatch
VAR
    Reactor : BatchReactor;
    Cycle : INT;
    ProductTemp : REAL := REAL#20.0;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Reactor.Initialize();
END_IF;
ProductTemp := ProductTemp + (REAL#0.02 * Reactor.SteamValve - REAL#0.03 * Reactor.CoolingValve - REAL#0.01 * (ProductTemp - REAL#20.0)) * REAL#0.1;
Reactor.Update(StartCommand := (Cycle >= 5) AND (Cycle < 600), AbortCommand := FALSE, LidClosedA := TRUE, LidClosedB := TRUE, EStopHealthy := TRUE,
               PressureReliefIntact := TRUE, AlarmReset := FALSE, RecipeId := INT#1, ProductTemp := ProductTemp, PH := SEL(Cycle >= 20, REAL#7.0, REAL#6.5),
               SampleOk := Cycle >= 500);
IF Cycle = 19 THEN
    ASSERT_EQUAL(EXPECTED := INT#110, ACTUAL := Reactor.SequenceStep);
    ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Reactor.SteamValve, DELTA := REAL#0.001);
    ASSERT_NEAR(EXPECTED := REAL#60.0, ACTUAL := Reactor.AgitatorSpeed, DELTA := REAL#0.001);
ELSIF Cycle = 20 THEN
    ASSERT_EQUAL(EXPECTED := INT#120, ACTUAL := Reactor.SequenceStep);
    ASSERT_NEAR(EXPECTED := REAL#100.0, ACTUAL := Reactor.SteamValve, DELTA := REAL#0.001);
ELSIF Cycle = 206 THEN
    ASSERT_EQUAL(EXPECTED := INT#120, ACTUAL := Reactor.SequenceStep);
ELSIF Cycle = 207 THEN
    ASSERT_EQUAL(EXPECTED := INT#130, ACTUAL := Reactor.SequenceStep);
ELSIF Cycle = 407 THEN
    ASSERT_EQUAL(EXPECTED := INT#130, ACTUAL := Reactor.SequenceStep);
ELSIF Cycle = 408 THEN
    ASSERT_EQUAL(EXPECTED := INT#140, ACTUAL := Reactor.SequenceStep);
ELSIF Cycle = 499 THEN
    ASSERT_EQUAL(EXPECTED := INT#140, ACTUAL := Reactor.SequenceStep);
    ASSERT_NEAR(EXPECTED := REAL#55.0, ACTUAL := ProductTemp, DELTA := REAL#0.05);
ELSIF Cycle = 500 THEN
    ASSERT_EQUAL(EXPECTED := INT#150, ACTUAL := Reactor.SequenceStep);
    ASSERT_NEAR(EXPECTED := REAL#100.0, ACTUAL := Reactor.CoolingValve, DELTA := REAL#0.001);
    ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Reactor.SteamValve, DELTA := REAL#0.001);
ELSIF Cycle = 545 THEN
    ASSERT_EQUAL(EXPECTED := INT#150, ACTUAL := Reactor.SequenceStep);
ELSIF Cycle = 546 THEN
    ASSERT_EQUAL(EXPECTED := INT#800, ACTUAL := Reactor.State);
    ASSERT_TRUE(IN := Reactor.BatchComplete);
    ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Reactor.CoolingValve, DELTA := REAL#0.001);
    ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Reactor.AgitatorSpeed, DELTA := REAL#0.001);
ELSIF Cycle = 600 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Reactor.State);
    ASSERT_FALSE(IN := Reactor.BatchComplete);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* In simulated time, at the task's 100 ms, recipe 3, base wash, with the product at 20 °C. Start is
   pressed in cycle 1 with a lid open: alarm 16#A002. The reset in cycle 5, the lid closed, returns to
   idle, and the start still held starts nothing. A new press in cycle 11 starts the batch, heating
   from cycle 12. The emergency stop is lost in cycle 20: alarm 16#A001, steam and agitator stop, the
   cooling opens fully. A reset in cycle 25, the stop still lost, changes nothing; the one in cycle 30
   returns to idle. A new press in cycle 36 starts the batch again from its first step, 310. The product
   reads 96 °C in cycle 40: alarm 16#A003. Worked out by hand. Catches alarms that hold until the PLC
   restarts or not at all, a reset that starts a batch, and a new batch that goes on from the step
   where the last one stopped. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ReactorAlarmsHoldUntilReset
VAR
    Reactor : BatchReactor;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Reactor.Initialize();
END_IF;
Reactor.Update(StartCommand := (Cycle < 10) OR ((Cycle >= 11) AND (Cycle < 35)) OR (Cycle >= 36), AbortCommand := FALSE,
               LidClosedA := Cycle >= 5, LidClosedB := TRUE, EStopHealthy := (Cycle < 20) OR (Cycle >= 30), PressureReliefIntact := TRUE,
               AlarmReset := (Cycle = 5) OR (Cycle = 25) OR (Cycle = 30), RecipeId := INT#3, ProductTemp := SEL(Cycle >= 40, REAL#20.0, REAL#96.0),
               PH := REAL#7.0, SampleOk := FALSE);
IF Cycle = 1 THEN
    ASSERT_EQUAL(EXPECTED := INT#900, ACTUAL := Reactor.State);
    ASSERT_EQUAL(EXPECTED := DWORD#16#A002, ACTUAL := Reactor.AlarmCode);
ELSIF Cycle = 5 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Reactor.State);
ELSIF Cycle = 9 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Reactor.State);
ELSIF Cycle = 12 THEN
    ASSERT_EQUAL(EXPECTED := INT#320, ACTUAL := Reactor.SequenceStep);
    ASSERT_NEAR(EXPECTED := REAL#100.0, ACTUAL := Reactor.SteamValve, DELTA := REAL#0.001);
    ASSERT_NEAR(EXPECTED := REAL#40.0, ACTUAL := Reactor.AgitatorSpeed, DELTA := REAL#0.001);
ELSIF Cycle = 20 THEN
    ASSERT_EQUAL(EXPECTED := INT#900, ACTUAL := Reactor.State);
    ASSERT_EQUAL(EXPECTED := DWORD#16#A001, ACTUAL := Reactor.AlarmCode);
    ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Reactor.SteamValve, DELTA := REAL#0.001);
    ASSERT_NEAR(EXPECTED := REAL#100.0, ACTUAL := Reactor.CoolingValve, DELTA := REAL#0.001);
    ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Reactor.AgitatorSpeed, DELTA := REAL#0.001);
ELSIF Cycle = 25 THEN
    ASSERT_EQUAL(EXPECTED := INT#900, ACTUAL := Reactor.State);
ELSIF Cycle = 30 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Reactor.State);
ELSIF Cycle = 34 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Reactor.State);
ELSIF Cycle = 36 THEN
    ASSERT_EQUAL(EXPECTED := INT#100, ACTUAL := Reactor.State);
    ASSERT_EQUAL(EXPECTED := INT#310, ACTUAL := Reactor.SequenceStep);
ELSIF Cycle = 40 THEN
    ASSERT_EQUAL(EXPECTED := INT#900, ACTUAL := Reactor.State);
    ASSERT_EQUAL(EXPECTED := DWORD#16#A003, ACTUAL := Reactor.AlarmCode);
    ASSERT_NEAR(EXPECTED := REAL#100.0, ACTUAL := Reactor.CoolingValve, DELTA := REAL#0.001);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* In simulated time, at the task's 100 ms, recipe 2, polymer, with the product at 72 °C. The batch
   starts in cycle 1, step 210, and is not complete there; it reaches the hold, 230, in cycle 3, and
   the hold of 30 s counts from cycle 4 to cycle 304, step 240. The laboratory releases the sample in
   cycle 310, but at pH 6.2 the batch waits; at pH 6.8 in cycle 320 it cools, step 250. Worked out by
   hand. Catches a batch that is complete at its first step, as this example's polymer batch was, and
   a sample released without the recipe's own pH check. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ReactorChecksThePolymerSample
VAR
    Reactor : BatchReactor;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Reactor.Initialize();
END_IF;
Reactor.Update(StartCommand := TRUE, AbortCommand := FALSE, LidClosedA := TRUE, LidClosedB := TRUE, EStopHealthy := TRUE, PressureReliefIntact := TRUE,
               AlarmReset := FALSE, RecipeId := INT#2, ProductTemp := REAL#72.0, PH := SEL(Cycle >= 320, REAL#6.2, REAL#6.8), SampleOk := Cycle >= 310);
IF Cycle = 1 THEN
    ASSERT_EQUAL(EXPECTED := INT#210, ACTUAL := Reactor.SequenceStep);
    ASSERT_FALSE(IN := Reactor.BatchComplete);
ELSIF Cycle = 3 THEN
    ASSERT_EQUAL(EXPECTED := INT#230, ACTUAL := Reactor.SequenceStep);
ELSIF Cycle = 303 THEN
    ASSERT_EQUAL(EXPECTED := INT#230, ACTUAL := Reactor.SequenceStep);
ELSIF Cycle = 304 THEN
    ASSERT_EQUAL(EXPECTED := INT#240, ACTUAL := Reactor.SequenceStep);
ELSIF Cycle = 319 THEN
    ASSERT_EQUAL(EXPECTED := INT#240, ACTUAL := Reactor.SequenceStep);
ELSIF Cycle = 320 THEN
    ASSERT_EQUAL(EXPECTED := INT#250, ACTUAL := Reactor.SequenceStep);
    ASSERT_NEAR(EXPECTED := REAL#100.0, ACTUAL := Reactor.CoolingValve, DELTA := REAL#0.001);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* The factory hands out each recipe's procedure at its first step, and flags an unknown recipe. Each
   recipe overrides only its own checks: the acid charge must be below pH 6.8 before it heats, the
   polymer sample at least pH 6.5. Catches a procedure handed out at the step where its last batch
   ended, as this example's factory did. *)
TEST_PROGRAM FactoryBuildsEachRecipeAtItsFirstStep
VAR
    Factory : SequencerFactory;
    Sequencer : IBatchSequencer;
    Acid : AcidSequencer;
    Polymer : PolymerSequencer;
END_VAR

Factory.Initialize();
Sequencer := Factory.Build(RecipeId := INT#2);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Sequencer.NameId);
ASSERT_EQUAL(EXPECTED := INT#210, ACTUAL := Sequencer.SequenceStep);
Sequencer.ExecuteStep(ProductTemp := REAL#20.0, PH := REAL#7.0, SampleOk := FALSE);
ASSERT_EQUAL(EXPECTED := INT#220, ACTUAL := Sequencer.SequenceStep);
Sequencer := Factory.Build(RecipeId := INT#2);
ASSERT_EQUAL(EXPECTED := INT#210, ACTUAL := Sequencer.SequenceStep);
ASSERT_FALSE(IN := Factory.InvalidRecipe);
Sequencer := Factory.Build(RecipeId := INT#4);
ASSERT_TRUE(IN := Factory.InvalidRecipe);
ASSERT_FALSE(IN := Acid.ReadyToHeat(PH := REAL#7.0));
ASSERT_TRUE(IN := Acid.ReadyToHeat(PH := REAL#6.5));
ASSERT_FALSE(IN := Polymer.SampleAccepted(PH := REAL#6.2));
ASSERT_TRUE(IN := Polymer.SampleAccepted(PH := REAL#6.8));
END_TEST_PROGRAM
