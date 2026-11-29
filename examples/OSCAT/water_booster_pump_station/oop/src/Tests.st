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
TEST_PROGRAM BoosterHoldsThePressureAndStagesTheLag
VAR
    Station : BoosterStation;
    Header : HeaderModel;
    Cycle : INT;
    Draw : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Station.Initialize(Pump1Seconds := UDINT#432000, Pump2Seconds := UDINT#72000, Pump3Seconds := UDINT#216000);
END_IF;
IF Cycle <= 600 THEN
    Draw := REAL#1.5;
ELSIF Cycle <= 1200 THEN
    Draw := REAL#3.0;
ELSE
    Draw := REAL#1.0;
END_IF;
Header(RunningPumps := Station.RunningPumpCount, SpeedPercent := Station.SpeedCommand, DrawBar := Draw);
Station.Update(StartCommand := TRUE, SuctionOk := TRUE, HeaderPressure := Header.PressureBar, PressureSetpoint := REAL#4.5);
IF Cycle = 600 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Station.LeadPumpId);
    ASSERT_FALSE(IN := Station.Pump1Running OR Station.Pump3Running);
    ASSERT_NEAR(EXPECTED := REAL#4.5, ACTUAL := Header.PressureBar, DELTA := REAL#0.01);
    ASSERT_NEAR(EXPECTED := REAL#85.71, ACTUAL := Station.SpeedCommand, DELTA := REAL#0.05);
ELSIF Cycle = 731 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Station.LagPumpId);
ELSIF Cycle = 732 THEN
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Station.LagPumpId);
    ASSERT_TRUE(IN := Station.Pump2Running AND Station.Pump3Running);
ELSIF Cycle = 1200 THEN
    ASSERT_NEAR(EXPECTED := REAL#4.5, ACTUAL := Header.PressureBar, DELTA := REAL#0.01);
    ASSERT_NEAR(EXPECTED := REAL#53.57, ACTUAL := Station.SpeedCommand, DELTA := REAL#0.05);
ELSIF Cycle = 1385 THEN
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Station.LagPumpId);
ELSIF Cycle = 1386 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Station.LagPumpId);
    ASSERT_FALSE(IN := Station.Pump3Running);
ELSIF Cycle = 1800 THEN
    ASSERT_NEAR(EXPECTED := REAL#4.5, ACTUAL := Header.PressureBar, DELTA := REAL#0.01);
    ASSERT_NEAR(EXPECTED := REAL#78.5, ACTUAL := Station.SpeedCommand, DELTA := REAL#0.1);
    ASSERT_EQUAL(EXPECTED := UDINT#72179, ACTUAL := Station.PumpRunSeconds(PumpId := INT#2));
    ASSERT_EQUAL(EXPECTED := UDINT#216065, ACTUAL := Station.PumpRunSeconds(PumpId := INT#3));
    ASSERT_EQUAL(EXPECTED := UDINT#432000, ACTUAL := Station.PumpRunSeconds(PumpId := INT#1));
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Pump 2 has 71,990 run seconds and pump 3 71,995. Pump 2 leads the first start and keeps the lead
   while it runs, without a single change through cycle 100, although its counter passes pump 3's
   in cycle 61; it ran 9.9 s, counted as 9 s, so at the next start, in cycle 111, pump 3 has the
   fewest run seconds and leads. Catches a station that never rotates and one that swaps pumps
   while they run. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM BoosterRotatesTheLeadAtTheNextStart
VAR
    Station : BoosterStation;
    Cycle : INT;
    LastLead : INT;
    LeadChanges : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Station.Initialize(Pump1Seconds := UDINT#432000, Pump2Seconds := UDINT#71990, Pump3Seconds := UDINT#71995);
END_IF;
Station.Update(StartCommand := Cycle <= 100 OR Cycle >= 111, SuctionOk := TRUE, HeaderPressure := REAL#4.0,
               PressureSetpoint := REAL#4.5);
IF Cycle >= 2 AND Cycle <= 100 AND Station.LeadPumpId <> LastLead THEN
    LeadChanges := LeadChanges + INT#1;
END_IF;
LastLead := Station.LeadPumpId;
IF Cycle = 1 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Station.LeadPumpId);
ELSIF Cycle = 100 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := LeadChanges);
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Station.LeadPumpId);
ELSIF Cycle = 105 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Station.LeadPumpId);
    ASSERT_FALSE(IN := Station.Pump2Running);
ELSIF Cycle = 111 THEN
    ASSERT_EQUAL(EXPECTED := UDINT#71999, ACTUAL := Station.PumpRunSeconds(PumpId := INT#2));
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Station.LeadPumpId);
    ASSERT_TRUE(IN := Station.Pump3Running AND NOT Station.Pump2Running);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Pump 2 leads; when it faults, in cycle 300, pump 3 takes over in the same scan. Suction is lost
   from cycle 400 to cycle 419: every pump stops, and the bus publishes one alarm, 16#A201, to both
   subscribers, not twenty; when the
   suction is back the station starts again with pump 3, as pump 2 is still faulted. When all three
   pumps have faulted, from cycle 500, the alarm for no pump left, 16#A202, is published once more.
   Catches a faulted lead that is not replaced, pumps that run dry, and an alarm published in every
   scan. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM BoosterReplacesAFaultedLeadAndStopsOnADryRun
VAR
    Station : BoosterStation;
    Header : HeaderModel;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Station.Initialize(Pump1Seconds := UDINT#432000, Pump2Seconds := UDINT#72000, Pump3Seconds := UDINT#216000);
END_IF;
Header(RunningPumps := Station.RunningPumpCount, SpeedPercent := Station.SpeedCommand, DrawBar := REAL#1.5);
Station.Update(StartCommand := TRUE, SuctionOk := Cycle < 400 OR Cycle >= 420, Pump1Fault := Cycle >= 500,
               Pump2Fault := Cycle >= 300, Pump3Fault := Cycle >= 500, HeaderPressure := Header.PressureBar,
               PressureSetpoint := REAL#4.5);
IF Cycle = 299 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Station.LeadPumpId);
ELSIF Cycle = 300 THEN
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Station.LeadPumpId);
    ASSERT_TRUE(IN := Station.Pump3Running AND NOT Station.Pump2Running);
    ASSERT_FALSE(IN := Station.AlarmActive);
ELSIF Cycle = 410 OR Cycle = 419 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Station.RunningPumpCount);
    ASSERT_TRUE(IN := Station.AlarmActive);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Station.HistorianAlarmCount);
    ASSERT_EQUAL(EXPECTED := DWORD#16#A201, ACTUAL := Station.LastAlarmCode);
ELSIF Cycle = 420 THEN
    ASSERT_FALSE(IN := Station.AlarmActive);
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Station.LeadPumpId);
ELSIF Cycle = 500 OR Cycle = 510 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Station.LeadPumpId);
    ASSERT_TRUE(IN := Station.AlarmActive);
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Station.HistorianAlarmCount);
    ASSERT_EQUAL(EXPECTED := DWORD#16#A202, ACTUAL := Station.LastAlarmCode);
    IF Cycle = 510 THEN
        TEST_FINISHED();
    END_IF;
END_IF;
END_TEST_PROGRAM

(* A pump on its own: Run starts it at the speed it is given, Stop stops it, and a faulted pump
   refuses to run. Catches a pump that runs while faulted. *)
TEST_PROGRAM BoosterPumpDriveRunsOnlyWhileHealthy
VAR
    Pump : PumpDrive;
END_VAR

Pump.Initialize();
Pump.Configure(PumpId := INT#5, RunSeconds := UDINT#36000);
Pump.Run(SpeedReference := REAL#75.0);
ASSERT_TRUE(IN := Pump.IsRunning);
ASSERT_NEAR(EXPECTED := REAL#75.0, ACTUAL := Pump.SpeedReference, DELTA := REAL#0.001);
Pump.Stop();
ASSERT_FALSE(IN := Pump.IsRunning);
Pump.SetFault(Faulted := TRUE);
ASSERT_FALSE(IN := Pump.IsHealthy);
Pump.Run(SpeedReference := REAL#80.0);
ASSERT_FALSE(IN := Pump.IsRunning);
ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Pump.SpeedReference, DELTA := REAL#0.001);
END_TEST_PROGRAM

(* A pump configured with 36,000 run seconds, 10 hours, runs for cycles 1 to 100 and then stops: its
   meter counts from cycle 2, so it ran 9.9 s, counted as 9 s, and the 5 s it stands still add
   nothing. Catches run seconds that do not count, and a meter that counts while the pump stands. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM BoosterPumpDriveCountsItsRunSeconds
VAR
    Pump : PumpDrive;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Pump.Initialize();
    Pump.Configure(PumpId := INT#1, RunSeconds := UDINT#36000);
END_IF;
IF Cycle <= 100 THEN
    Pump.Run(SpeedReference := REAL#60.0);
ELSE
    Pump.Stop();
END_IF;
IF Cycle = 150 THEN
    ASSERT_EQUAL(EXPECTED := UDINT#36009, ACTUAL := Pump.RunSeconds);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* The bus calls every subscriber with each alarm it publishes: the historian counts two alarms and
   the MQTT subscriber holds the last code. Catches a bus that calls only its first subscriber. *)
TEST_PROGRAM BoosterAlarmBusCallsEverySubscriber
VAR
    Bus : AlarmBus;
    Historian : HistorianAlarmSubscriber;
    Mqtt : MqttAlarmSubscriber;
END_VAR

Historian.Initialize();
Bus.Subscribe(Subscriber := Historian);
Bus.Subscribe(Subscriber := Mqtt);
Bus.Publish(ClassId := BYTE#1, Code := DWORD#16#A201, SourceId := INT#0);
Bus.Publish(ClassId := BYTE#1, Code := DWORD#16#A202, SourceId := INT#0);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Historian.Count);
ASSERT_EQUAL(EXPECTED := DWORD#16#A202, ACTUAL := Mqtt.LastCode);
END_TEST_PROGRAM
