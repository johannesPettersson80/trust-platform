(* The tests' simulated zone, not an oven: called once per 100 ms scan, the temperature settles,
   with a time constant of 30 s, towards 20 °C plus 2.5 K per % of heat; it starts at 20 °C. *)
FUNCTION_BLOCK ZoneModel
VAR_INPUT
    HeatPercent : REAL;
END_VAR
VAR_OUTPUT
    TemperatureC : REAL := REAL#20.0;
END_VAR

TemperatureC := TemperatureC + (REAL#20.0 + REAL#2.5 * HeatPercent - TemperatureC) * REAL#0.1 / REAL#30.0;
END_FUNCTION_BLOCK

(* In simulated time, at the task's 100 ms: bread in a cold zone. The zone needs 66 % of heat to hold
   185 °C, as 20 + 2.5 * 66 = 185. The controller's integral time equals the zone's 30 s, so after
   its first scans at full heat it settles near 66 % and the zone rises with its own lag: 165.40 °C
   in cycle 600 and 184.64 °C in cycle 1800, never above 185 °C. Worked out from the zone's and the
   controller's equations apart from the program. Catches a proportional-only zone, which would
   settle below 185 °C, and a controller that overshoots. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM OvenWarmsUpToTheBreadSetpoint
VAR
    Oven : TunnelOvenController;
    Zone : ZoneModel;
    Cycle : INT;
    PeakTemp : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Oven.Initialize();
END_IF;
Zone(HeatPercent := Oven.ZoneHeatCommand);
Oven.Update(ProductId := INT#1, ZoneTemp := Zone.TemperatureC, Overtemp := FALSE);
PeakTemp := MAX(PeakTemp, Zone.TemperatureC);
IF Cycle = 600 THEN
    ASSERT_NEAR(EXPECTED := REAL#165.40, ACTUAL := Zone.TemperatureC, DELTA := REAL#0.05);
ELSIF Cycle = 1800 THEN
    ASSERT_NEAR(EXPECTED := REAL#184.64, ACTUAL := Zone.TemperatureC, DELTA := REAL#0.05);
    ASSERT_NEAR(EXPECTED := REAL#66.0, ACTUAL := Oven.ZoneHeatCommand, DELTA := REAL#0.05);
    ASSERT_TRUE(IN := PeakTemp < REAL#185.0);
    ASSERT_NEAR(EXPECTED := REAL#35.0, ACTUAL := Oven.ConveyorSpeed, DELTA := REAL#0.001);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Bread, then pizza from cycle 1501, while the zone is near 185 °C: the conveyor goes to 55 % in
   the same scan, and the controller heats to 235 °C, where the zone needs 86 % of heat, as
   20 + 2.5 * 86 = 235: 234.96 °C in cycle 3600. Worked out from the zone's and the controller's
   equations apart from the program. Catches a profile that does not follow the product, and a
   setpoint left at bread's. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM OvenSwitchesToPizzaWhileRunning
VAR
    Oven : TunnelOvenController;
    Zone : ZoneModel;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Oven.Initialize();
END_IF;
Zone(HeatPercent := Oven.ZoneHeatCommand);
IF Cycle <= 1500 THEN
    Oven.Update(ProductId := INT#1, ZoneTemp := Zone.TemperatureC, Overtemp := FALSE);
ELSE
    Oven.Update(ProductId := INT#2, ZoneTemp := Zone.TemperatureC, Overtemp := FALSE);
END_IF;
IF Cycle = 1501 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Oven.ActiveProfileId);
    ASSERT_NEAR(EXPECTED := REAL#55.0, ACTUAL := Oven.ConveyorSpeed, DELTA := REAL#0.001);
ELSIF Cycle = 3600 THEN
    ASSERT_NEAR(EXPECTED := REAL#234.96, ACTUAL := Zone.TemperatureC, DELTA := REAL#0.05);
    ASSERT_NEAR(EXPECTED := REAL#86.0, ACTUAL := Oven.ZoneHeatCommand, DELTA := REAL#0.05);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Bread again; the overtemperature switch opens from cycle 2000 to cycle 2009. The heat is 0 in
   those scans, the zone falls from 184.82 to 179.94 °C, and in cycle 2010 the controller takes
   over again at 77.02 %, which its integral built up meanwhile. The switch opened once, so the
   bus publishes one event to both subscribers, not ten. Catches heat while the switch is open and an event counted in every
   scan. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM OvenCutsTheHeatOnOvertempAndReportsItOnce
VAR
    Oven : TunnelOvenController;
    Zone : ZoneModel;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Oven.Initialize();
END_IF;
Zone(HeatPercent := Oven.ZoneHeatCommand);
Oven.Update(ProductId := INT#1, ZoneTemp := Zone.TemperatureC, Overtemp := Cycle >= 2000 AND Cycle <= 2009);
IF Cycle = 2000 THEN
    ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Oven.ZoneHeatCommand, DELTA := REAL#0.001);
ELSIF Cycle = 2009 THEN
    ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Oven.ZoneHeatCommand, DELTA := REAL#0.001);
    ASSERT_NEAR(EXPECTED := REAL#179.94, ACTUAL := Zone.TemperatureC, DELTA := REAL#0.05);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Oven.QualityEventCount);
    ASSERT_EQUAL(EXPECTED := WORD#16#A601, ACTUAL := Oven.LastEventCode);
ELSIF Cycle = 2010 THEN
    ASSERT_NEAR(EXPECTED := REAL#77.02, ACTUAL := Oven.ZoneHeatCommand, DELTA := REAL#0.05);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Oven.QualityEventCount);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* A pizza profile on its own: number 2, 235 °C and the conveyor at 55 %. Catches a profile with
   another product's numbers. *)
TEST_PROGRAM OvenPizzaProfileReportsItsNumbers
VAR
    Pizza : PizzaProfile;
END_VAR

ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Pizza.ProfileId);
ASSERT_NEAR(EXPECTED := REAL#235.0, ACTUAL := Pizza.Setpoint, DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#55.0, ACTUAL := Pizza.ConveyorSpeed(), DELTA := REAL#0.001);
END_TEST_PROGRAM

(* A historian subscriber on its own counts every event it is given: three calls, three events.
   Catches a subscriber that counts only distinct codes. *)
TEST_PROGRAM OvenHistorianSubscriberCountsAllEvents
VAR
    Sub : OvenHistorianSubscriber;
END_VAR

Sub.OnOvenEvent(EventClass := BYTE#3, EventCode := WORD#16#A601, ProfileId := INT#1);
Sub.OnOvenEvent(EventClass := BYTE#3, EventCode := WORD#16#A601, ProfileId := INT#2);
Sub.OnOvenEvent(EventClass := BYTE#1, EventCode := WORD#16#B001, ProfileId := INT#2);
ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Sub.EventCount);
END_TEST_PROGRAM

(* A product number other than 1 or 2 selects bread, so that a stray input never leaves the oven
   without a profile. Catches an unknown product without a profile. *)
TEST_PROGRAM OvenUnknownProductIdDefaultsToBread
VAR
    Oven : TunnelOvenController;
END_VAR

Oven.Initialize();
Oven.Update(ProductId := INT#42, ZoneTemp := REAL#180.0, Overtemp := FALSE);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Oven.ActiveProfileId);
ASSERT_NEAR(EXPECTED := REAL#35.0, ACTUAL := Oven.ConveyorSpeed, DELTA := REAL#0.001);
Oven.Update(ProductId := INT#-1, ZoneTemp := REAL#180.0, Overtemp := FALSE);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Oven.ActiveProfileId);
END_TEST_PROGRAM
