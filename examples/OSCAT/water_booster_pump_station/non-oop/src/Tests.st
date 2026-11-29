(* The tests' simulated header, not a plant: called once per 100 ms scan, the pressure, in bar,
   settles in a first-order lag of 2 s towards 0.07 bar per % of the summed speeds of the running
   pumps, less what the consumers draw. *)
FUNCTION_BLOCK HeaderModel
VAR_INPUT
    RunningPumps : INT;
    SpeedPercent : REAL;
    DrawBar : REAL;
END_VAR
VAR_OUTPUT
    PressureBar : REAL;
END_VAR

PressureBar := PressureBar + (MAX(REAL#0.0, REAL#0.07 * INT_TO_REAL(RunningPumps) * SpeedPercent - DrawBar) - PressureBar) * REAL#0.1 / REAL#2.0;
END_FUNCTION_BLOCK

(* In simulated time, at the task's 100 ms: the consumers draw 1.5 bar's worth for 60 s, 3 bar for
   the next 60 s, then 1 bar. The station starts in cycle 1 with pump 2, which has the fewest run
   seconds, and brings the header to 4.5 bar: at 60 s pump 2 runs alone at 85.71 %, as
   0.07 * 85.71 - 1.5 = 4.5. At 3 bar one pump cannot hold 4.5 bar: the speed reaches 95 % in cycle
   632, and 10 s later, in cycle 732, the lag starts, pump 3, which has fewer run seconds than
   pump 1; at 120 s the two run at 53.57 %, as 0.07 * 2 * 53.57 - 3 = 4.5. At 1 bar their speed
   falls to 40 % in cycle 1286, and the lag stops 10 s later, in cycle 1386; at 180 s pump 2 holds
   the header alone at 78.5 %. Pump 2 has run 179.9 s, counted as 179 s, and pump 3 65.4 s,
   counted as 65 s. Worked out from the station's and the header's equations apart from the
   program. Catches a station without staging, a lag that starts at once or never stops, the wrong
   pump picked, and run seconds that do not count. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicBoosterHoldsThePressureAndStagesTheLag
VAR
    Station : ClassicBoosterStation;
    Header : HeaderModel;
    Cycle : INT;
    Draw : REAL;
    Seconds1 : UDINT := UDINT#432000;
    Seconds2 : UDINT := UDINT#72000;
    Seconds3 : UDINT := UDINT#216000;
END_VAR

Cycle := Cycle + 1;
IF Cycle <= 600 THEN
    Draw := REAL#1.5;
ELSIF Cycle <= 1200 THEN
    Draw := REAL#3.0;
ELSE
    Draw := REAL#1.0;
END_IF;
Header(RunningPumps := BOOL_TO_INT(Station.Pump1Run) + BOOL_TO_INT(Station.Pump2Run) + BOOL_TO_INT(Station.Pump3Run),
       SpeedPercent := Station.SpeedCommand, DrawBar := Draw);
Station(StartCommand := TRUE, SuctionOk := TRUE, HeaderPressure := Header.PressureBar, PressureSetpoint := REAL#4.5,
        Pump1Seconds := Seconds1, Pump2Seconds := Seconds2, Pump3Seconds := Seconds3);
IF Cycle = 600 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Station.LeadPump);
    ASSERT_FALSE(IN := Station.Pump1Run OR Station.Pump3Run);
    ASSERT_NEAR(EXPECTED := REAL#4.5, ACTUAL := Header.PressureBar, DELTA := REAL#0.01);
    ASSERT_NEAR(EXPECTED := REAL#85.71, ACTUAL := Station.SpeedCommand, DELTA := REAL#0.05);
ELSIF Cycle = 731 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Station.LagPump);
ELSIF Cycle = 732 THEN
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Station.LagPump);
    ASSERT_TRUE(IN := Station.Pump2Run AND Station.Pump3Run);
ELSIF Cycle = 1200 THEN
    ASSERT_NEAR(EXPECTED := REAL#4.5, ACTUAL := Header.PressureBar, DELTA := REAL#0.01);
    ASSERT_NEAR(EXPECTED := REAL#53.57, ACTUAL := Station.SpeedCommand, DELTA := REAL#0.05);
ELSIF Cycle = 1385 THEN
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Station.LagPump);
ELSIF Cycle = 1386 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Station.LagPump);
    ASSERT_FALSE(IN := Station.Pump3Run);
ELSIF Cycle = 1800 THEN
    ASSERT_NEAR(EXPECTED := REAL#4.5, ACTUAL := Header.PressureBar, DELTA := REAL#0.01);
    ASSERT_NEAR(EXPECTED := REAL#78.5, ACTUAL := Station.SpeedCommand, DELTA := REAL#0.1);
    ASSERT_EQUAL(EXPECTED := UDINT#72179, ACTUAL := Seconds2);
    ASSERT_EQUAL(EXPECTED := UDINT#216065, ACTUAL := Seconds3);
    ASSERT_EQUAL(EXPECTED := UDINT#432000, ACTUAL := Seconds1);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Pump 2 has 71,990 run seconds and pump 3 71,995. Pump 2 leads the first start and keeps the lead
   while it runs, without a single change through cycle 100, although its counter passes pump 3's
   in cycle 61; it ran 9.9 s, counted as 9 s, so at the next start, in cycle 111, pump 3 has the
   fewest run seconds and leads. Catches a station that never rotates and one that swaps pumps
   while they run. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicBoosterRotatesTheLeadAtTheNextStart
VAR
    Station : ClassicBoosterStation;
    Cycle : INT;
    Seconds1 : UDINT := UDINT#432000;
    Seconds2 : UDINT := UDINT#71990;
    Seconds3 : UDINT := UDINT#71995;
    LastLead : INT;
    LeadChanges : INT;
END_VAR

Cycle := Cycle + 1;
Station(StartCommand := Cycle <= 100 OR Cycle >= 111, SuctionOk := TRUE, HeaderPressure := REAL#4.0,
        PressureSetpoint := REAL#4.5, Pump1Seconds := Seconds1, Pump2Seconds := Seconds2, Pump3Seconds := Seconds3);
IF Cycle >= 2 AND Cycle <= 100 AND Station.LeadPump <> LastLead THEN
    LeadChanges := LeadChanges + INT#1;
END_IF;
LastLead := Station.LeadPump;
IF Cycle = 1 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Station.LeadPump);
ELSIF Cycle = 100 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := LeadChanges);
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Station.LeadPump);
ELSIF Cycle = 105 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Station.LeadPump);
    ASSERT_FALSE(IN := Station.Pump2Run);
ELSIF Cycle = 111 THEN
    ASSERT_EQUAL(EXPECTED := UDINT#71999, ACTUAL := Seconds2);
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Station.LeadPump);
    ASSERT_TRUE(IN := Station.Pump3Run AND NOT Station.Pump2Run);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Pump 2 leads; when it faults, in cycle 300, pump 3 takes over in the same scan. Suction is lost
   from cycle 400 to cycle 419: every pump stops, and one alarm is counted, not twenty; when the
   suction is back the station starts again with pump 3, as pump 2 is still faulted. When all three
   pumps have faulted, from cycle 500, the alarm for no pump left is counted once more. Catches a
   faulted lead that is not replaced, pumps that run dry, and an alarm counted in every scan. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicBoosterReplacesAFaultedLeadAndStopsOnADryRun
VAR
    Station : ClassicBoosterStation;
    Header : HeaderModel;
    Cycle : INT;
    Seconds1 : UDINT := UDINT#432000;
    Seconds2 : UDINT := UDINT#72000;
    Seconds3 : UDINT := UDINT#216000;
END_VAR

Cycle := Cycle + 1;
Header(RunningPumps := BOOL_TO_INT(Station.Pump1Run) + BOOL_TO_INT(Station.Pump2Run) + BOOL_TO_INT(Station.Pump3Run),
       SpeedPercent := Station.SpeedCommand, DrawBar := REAL#1.5);
Station(StartCommand := TRUE, SuctionOk := Cycle < 400 OR Cycle >= 420, Pump1Fault := Cycle >= 500,
        Pump2Fault := Cycle >= 300, Pump3Fault := Cycle >= 500, HeaderPressure := Header.PressureBar,
        PressureSetpoint := REAL#4.5, Pump1Seconds := Seconds1, Pump2Seconds := Seconds2, Pump3Seconds := Seconds3);
IF Cycle = 299 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Station.LeadPump);
ELSIF Cycle = 300 THEN
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Station.LeadPump);
    ASSERT_TRUE(IN := Station.Pump3Run AND NOT Station.Pump2Run);
    ASSERT_FALSE(IN := Station.AlarmActive);
ELSIF Cycle = 410 OR Cycle = 419 THEN
    ASSERT_FALSE(IN := Station.Pump1Run OR Station.Pump2Run OR Station.Pump3Run);
    ASSERT_TRUE(IN := Station.AlarmActive);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Station.AlarmCount);
ELSIF Cycle = 420 THEN
    ASSERT_FALSE(IN := Station.AlarmActive);
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Station.LeadPump);
ELSIF Cycle = 500 OR Cycle = 510 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Station.LeadPump);
    ASSERT_TRUE(IN := Station.AlarmActive);
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Station.AlarmCount);
    IF Cycle = 510 THEN
        TEST_FINISHED();
    END_IF;
END_IF;
END_TEST_PROGRAM
