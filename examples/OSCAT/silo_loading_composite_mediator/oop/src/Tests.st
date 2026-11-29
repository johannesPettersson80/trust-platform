(* The tests' silos, not a plant: called once per 100 ms scan, the silo whose diverter is set gains
   0.125 % of its volume for each scan the feeder ran before, 1.25 % a second; 0.125 is exact in
   binary, so the sums are too. *)
FUNCTION_BLOCK SiloModel
VAR_INPUT
    FeederRan : BOOL;
    Diverter1 : BOOL;
    Diverter2 : BOOL;
    Diverter3 : BOOL;
END_VAR
VAR_OUTPUT
    Level1 : REAL := REAL#80.0;
    Level2 : REAL := REAL#50.0;
    Level3 : REAL := REAL#60.0;
END_VAR

IF FeederRan AND Diverter1 THEN
    Level1 := Level1 + REAL#0.125;
ELSIF FeederRan AND Diverter2 THEN
    Level2 := Level2 + REAL#0.125;
ELSIF FeederRan AND Diverter3 THEN
    Level3 := Level3 + REAL#0.125;
END_IF;
END_FUNCTION_BLOCK

(* In simulated time, at the task's 100 ms: silos 1 and 2 ask for material, at 80 and 50 %. Silo 2,
   the emptiest, gets the route in cycle 1 and fills by 0.125 % a scan: 90 % in cycle 321, not yet
   full, and 90.125 % in cycle 322, full, so the feeder stops and the blower purges with diverter 2
   still set until cycle 421. In cycle 422 the route is free and silo 1 gets it; it passes 90 % in
   cycle 503, purges, and in cycle 603 the blower stops, as silo 2, still above 85 %, is not ready.
   Worked out by hand from the loader's rules and the model. Catches a diverter moved with material
   in the line, a full silo filled on, and the fuller silo served first. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM SiloLoaderPurgesBeforeItSwitches
VAR
    Loader : SiloLoadingSystem;
    Silos : SiloModel;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Loader.Initialize();
END_IF;
Silos(FeederRan := Loader.FeederRunning, Diverter1 := Loader.ActiveSiloId = INT#1, Diverter2 := Loader.ActiveSiloId = INT#2,
      Diverter3 := Loader.ActiveSiloId = INT#3);
Loader.Update(Request1 := TRUE, Level1 := Silos.Level1, Request2 := TRUE, Level2 := Silos.Level2, Request3 := FALSE,
              Level3 := Silos.Level3);
IF Cycle = 1 OR Cycle = 321 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Loader.ActiveSiloId);
    ASSERT_TRUE(IN := Loader.FeederRunning AND Loader.BlowerRunning AND (Loader.ActiveSiloId = INT#2));
ELSIF Cycle = 322 OR Cycle = 421 THEN
    ASSERT_TRUE(IN := Loader.Purging AND Loader.BlowerRunning AND (Loader.ActiveSiloId = INT#2));
    ASSERT_FALSE(IN := Loader.FeederRunning OR (Loader.ActiveSiloId = INT#1));
ELSIF Cycle = 422 THEN
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Loader.ActiveSiloId);
    ASSERT_TRUE(IN := Loader.FeederRunning AND (Loader.ActiveSiloId = INT#1) AND NOT (Loader.ActiveSiloId = INT#2));
ELSIF Cycle = 503 THEN
    ASSERT_TRUE(IN := Loader.Purging AND (Loader.ActiveSiloId = INT#1));
ELSIF Cycle = 603 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Loader.ActiveSiloId);
    ASSERT_FALSE(IN := Loader.BlowerRunning);
    ASSERT_NEAR(EXPECTED := REAL#90.125, ACTUAL := Silos.Level2, DELTA := REAL#0.0001);
    ASSERT_NEAR(EXPECTED := REAL#90.125, ACTUAL := Silos.Level1, DELTA := REAL#0.0001);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Silo 3 asks, at 60 %, and stops asking in cycle 51 while it is filling: the feeder stops at once
   and the line purges until cycle 150, as it does for a full silo. Catches a dropped request that
   stops the blower with material in the line. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM SiloLoaderPurgesWhenARequestDrops
VAR
    Loader : SiloLoadingSystem;
    Silos : SiloModel;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Loader.Initialize();
END_IF;
Silos(FeederRan := Loader.FeederRunning, Diverter1 := Loader.ActiveSiloId = INT#1, Diverter2 := Loader.ActiveSiloId = INT#2,
      Diverter3 := Loader.ActiveSiloId = INT#3);
Loader.Update(Request1 := FALSE, Level1 := Silos.Level1, Request2 := FALSE, Level2 := Silos.Level2, Request3 := Cycle <= 50,
              Level3 := Silos.Level3);
IF Cycle = 50 THEN
    ASSERT_TRUE(IN := Loader.FeederRunning AND (Loader.ActiveSiloId = INT#3));
ELSIF Cycle = 51 OR Cycle = 150 THEN
    ASSERT_TRUE(IN := Loader.Purging AND Loader.BlowerRunning AND (Loader.ActiveSiloId = INT#3));
    ASSERT_FALSE(IN := Loader.FeederRunning);
ELSIF Cycle = 151 THEN
    ASSERT_FALSE(IN := Loader.BlowerRunning OR (Loader.ActiveSiloId = INT#3));
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* One silo on its own: full above 90 %, and still full at 87 %, inside the band, until it is below
   85 %. Catches a silo that is ready again as soon as it drops below 90 %, which would start and stop
   the line for every few kilograms. *)
TEST_PROGRAM SiloNodeStaysFullUntilBelowEightyFive
VAR
    Silo : SiloNode;
END_VAR

Silo.Configure(Id := INT#2);
Silo.UpdateSilo(Request := TRUE, LevelPct := REAL#90.0);
ASSERT_FALSE(IN := Silo.HighLevel);
Silo.UpdateSilo(Request := TRUE, LevelPct := REAL#90.5);
ASSERT_TRUE(IN := Silo.HighLevel);
Silo.UpdateSilo(Request := TRUE, LevelPct := REAL#87.0);
ASSERT_TRUE(IN := Silo.HighLevel);
Silo.UpdateSilo(Request := TRUE, LevelPct := REAL#84.5);
ASSERT_FALSE(IN := Silo.HighLevel);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Silo.SiloId);
END_TEST_PROGRAM
