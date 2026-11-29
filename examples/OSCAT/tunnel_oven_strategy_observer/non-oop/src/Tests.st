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
TEST_PROGRAM ClassicOvenWarmsUpToTheBreadSetpoint
VAR
    Oven : ClassicTunnelOven;
    Zone : ZoneModel;
    Cycle : INT;
    PeakTemp : REAL;
END_VAR

Cycle := Cycle + 1;
Zone(HeatPercent := Oven.HeatCommand);
Oven(ProductId := INT#1, ZoneTemp := Zone.TemperatureC, Overtemp := FALSE);
PeakTemp := MAX(PeakTemp, Zone.TemperatureC);
IF Cycle = 600 THEN
    ASSERT_NEAR(EXPECTED := REAL#165.40, ACTUAL := Zone.TemperatureC, DELTA := REAL#0.05);
ELSIF Cycle = 1800 THEN
    ASSERT_NEAR(EXPECTED := REAL#184.64, ACTUAL := Zone.TemperatureC, DELTA := REAL#0.05);
    ASSERT_NEAR(EXPECTED := REAL#66.0, ACTUAL := Oven.HeatCommand, DELTA := REAL#0.05);
    ASSERT_TRUE(IN := PeakTemp < REAL#185.0);
    ASSERT_NEAR(EXPECTED := REAL#35.0, ACTUAL := Oven.ConveyorSpeed, DELTA := REAL#0.001);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Bread again; the overtemperature switch opens from cycle 2000 to cycle 2009. The heat is 0 in
   those scans, the zone falls from 184.82 to 179.94 °C, and in cycle 2010 the controller takes
   over again at 77.02 %, which its integral built up meanwhile. The switch opened once, so one
   event counts, not ten. Catches heat while the switch is open and an event counted in every
   scan. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicOvenCutsTheHeatOnOvertemp
VAR
    Oven : ClassicTunnelOven;
    Zone : ZoneModel;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
Zone(HeatPercent := Oven.HeatCommand);
Oven(ProductId := INT#1, ZoneTemp := Zone.TemperatureC, Overtemp := Cycle >= 2000 AND Cycle <= 2009);
IF Cycle = 2000 THEN
    ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Oven.HeatCommand, DELTA := REAL#0.001);
ELSIF Cycle = 2009 THEN
    ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Oven.HeatCommand, DELTA := REAL#0.001);
    ASSERT_NEAR(EXPECTED := REAL#179.94, ACTUAL := Zone.TemperatureC, DELTA := REAL#0.05);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Oven.OvertempEvents);
ELSIF Cycle = 2010 THEN
    ASSERT_NEAR(EXPECTED := REAL#77.02, ACTUAL := Oven.HeatCommand, DELTA := REAL#0.05);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Oven.OvertempEvents);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
