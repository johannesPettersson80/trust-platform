TEST_PROGRAM BoilerStationFacadeReturnsStableSnapshot
VAR
    Room : BoilerStation;
    Snapshot : BoilerStationStatus;
END_VAR

Room.Initialize();
Room.Start();
Snapshot := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#55.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
ASSERT_TRUE(IN := Snapshot.OverallReady);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Snapshot.LeadBoilerId);
ASSERT_TRUE(IN := Snapshot.LagBoilerActive);
ASSERT_TRUE(IN := Snapshot.LeadBoilerLoad > REAL#60.0);
END_TEST_PROGRAM

TEST_PROGRAM BoilerAlarmBusFansOutToHistorianAndMqtt
VAR
    Room : BoilerStation;
    Snapshot : BoilerStationStatus;
END_VAR

Room.Initialize();
Room.Start();
Snapshot := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#60.0, ReturnTemp := REAL#45.0, GasPressureOk := FALSE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#50.0);
ASSERT_TRUE(IN := Snapshot.ActiveAlarmCount > INT#0);
ASSERT_EQUAL(EXPECTED := BYTE#3, ACTUAL := Snapshot.HighestAlarmClass);
ASSERT_TRUE(IN := Room.MqttPublishReady);
END_TEST_PROGRAM

(* Multi-scan facade test: drives BoilerStation through a healthy scan, a gas pressure fault and
   its recovery without re-Initializing between scans. ActiveAlarmCount is the historian's count of
   the alarms raised: none while healthy, one for the fault, and still one after the recovery. *)
TEST_PROGRAM BoilerStationSnapshotTracksScanStateChanges
VAR
    Room : BoilerStation;
    SnapshotHealthy : BoilerStationStatus;
    SnapshotAlarmed : BoilerStationStatus;
    SnapshotRecovered : BoilerStationStatus;
END_VAR

Room.Initialize();
Room.Start();

(* Scan 1: healthy *)
SnapshotHealthy := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#55.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
ASSERT_TRUE(IN := SnapshotHealthy.OverallReady);
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := SnapshotHealthy.ActiveAlarmCount);
(* The burner's start is the meter's first count, read as a number of cubic metres: 1.0, not
   the REAL whose bit pattern is DWORD#1 (IEC 61131-3 Table 25 makes DWORD_TO_REAL a binary
   transfer). *)
ASSERT_EQUAL(EXPECTED := REAL#1.0, ACTUAL := SnapshotHealthy.GasMeterReadingM3);

(* Scan 2: gas pressure fault (Class A) *)
SnapshotAlarmed := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#55.0, ReturnTemp := REAL#45.0, GasPressureOk := FALSE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := SnapshotAlarmed.ActiveAlarmCount);

(* Scan 3: gas pressure recovers; no new alarm is raised *)
SnapshotRecovered := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#55.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := SnapshotRecovered.ActiveAlarmCount);
END_TEST_PROGRAM

(* Stop() prevents firing regardless of demand. *)
TEST_PROGRAM BoilerStationStopBlocksFiringEvenWithDemand
VAR
    Room : BoilerStation;
    SnapshotStarted : BoilerStationStatus;
    SnapshotStopped : BoilerStationStatus;
END_VAR
Room.Initialize();
Room.Start();
SnapshotStarted := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#55.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
ASSERT_TRUE(IN := SnapshotStarted.OverallReady);

(* After Stop, lead boiler load is zero even with demand *)
Room.Stop();
SnapshotStopped := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#55.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
ASSERT_FALSE(IN := SnapshotStopped.OverallReady);
ASSERT_EQUAL(EXPECTED := REAL#0.0, ACTUAL := SnapshotStopped.LeadBoilerLoad);
ASSERT_FALSE(IN := SnapshotStopped.LagBoilerActive);
END_TEST_PROGRAM

(* Low-water alarm is class A. *)
TEST_PROGRAM BoilerStationLowWaterTripsClassAAlarm
VAR
    Room : BoilerStation;
    Snapshot : BoilerStationStatus;
END_VAR
Room.Initialize();
Room.Start();
Snapshot := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#55.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := FALSE, EStopHealthy := TRUE, HeatDemand := REAL#50.0);
ASSERT_TRUE(IN := Snapshot.ActiveAlarmCount > INT#0);
ASSERT_EQUAL(EXPECTED := BYTE#3, ACTUAL := Snapshot.HighestAlarmClass);
END_TEST_PROGRAM

(* E-stop trip overrides everything. *)
TEST_PROGRAM BoilerStationEStopTripsClassAAlarm
VAR
    Room : BoilerStation;
    Snapshot : BoilerStationStatus;
END_VAR
Room.Initialize();
Room.Start();
Snapshot := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#55.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := FALSE, HeatDemand := REAL#50.0);
ASSERT_TRUE(IN := Snapshot.ActiveAlarmCount > INT#0);
ASSERT_EQUAL(EXPECTED := BYTE#3, ACTUAL := Snapshot.HighestAlarmClass);
END_TEST_PROGRAM

(* Multiple simultaneous Class-A alarms. *)
TEST_PROGRAM BoilerStationHandlesMultipleSimultaneousAlarms
VAR
    Room : BoilerStation;
    Snapshot : BoilerStationStatus;
END_VAR
Room.Initialize();
Room.Start();
(* Three Class-A conditions at once: gas, water, e-stop *)
Snapshot := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#55.0, ReturnTemp := REAL#45.0, GasPressureOk := FALSE, LowWaterOk := FALSE, EStopHealthy := FALSE, HeatDemand := REAL#50.0);
ASSERT_TRUE(IN := Snapshot.ActiveAlarmCount >= INT#1);
ASSERT_EQUAL(EXPECTED := BYTE#3, ACTUAL := Snapshot.HighestAlarmClass);
END_TEST_PROGRAM

(* Demand below lag threshold: lag boiler not active. *)
TEST_PROGRAM BoilerStationLowDemandDoesNotActivateLagBoiler
VAR
    Room : BoilerStation;
    Snapshot : BoilerStationStatus;
END_VAR
Room.Initialize();
Room.Start();
(* Low heat demand - only the lead boiler should run *)
Snapshot := Room.Update(OutdoorTemp := REAL#10.0, SupplyTemp := REAL#55.0, ReturnTemp := REAL#50.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#15.0);
ASSERT_FALSE(IN := Snapshot.LagBoilerActive);
END_TEST_PROGRAM

(* Subsequent Update calls without re-Start retain Started state. *)
TEST_PROGRAM BoilerStationStartIsOneShotInitialization
VAR
    Room : BoilerStation;
    Snapshot1 : BoilerStationStatus;
    Snapshot2 : BoilerStationStatus;
    Snapshot3 : BoilerStationStatus;
END_VAR
Room.Initialize();
Room.Start();

(* Drive three healthy scans without re-Start *)
Snapshot1 := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#55.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
Snapshot2 := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#55.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
Snapshot3 := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#55.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);

ASSERT_TRUE(IN := Snapshot1.OverallReady);
ASSERT_TRUE(IN := Snapshot2.OverallReady);
ASSERT_TRUE(IN := Snapshot3.OverallReady);
END_TEST_PROGRAM

(* A permissive trip raises one alarm however long it lasts, stops both boilers, and the station
   stays stopped when the permissives return until a new Start. At 0 °C outside the setpoint is
   70 °C, and a supply of 70 °C raises no deviation alarm. Catches an alarm per scan, a trip that
   leaves the snapshot's load (and so the boilers' enable outputs) on, and a restart without a
   Start. *)
TEST_PROGRAM BoilerStationTripRaisesOneAlarmAndNeedsANewStart
VAR
    Room : BoilerStation;
    Snapshot : BoilerStationStatus;
END_VAR

Room.Initialize();
Room.Start();
Snapshot := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#70.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
ASSERT_TRUE(IN := Snapshot.LagBoilerActive);
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Snapshot.ActiveAlarmCount);
Snapshot := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#70.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := FALSE, HeatDemand := REAL#80.0);
Snapshot := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#70.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := FALSE, HeatDemand := REAL#80.0);
Snapshot := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#70.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := FALSE, HeatDemand := REAL#80.0);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Snapshot.ActiveAlarmCount);
ASSERT_EQUAL(EXPECTED := REAL#0.0, ACTUAL := Snapshot.LeadBoilerLoad);
ASSERT_FALSE(IN := Snapshot.LagBoilerActive);
Snapshot := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#70.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
ASSERT_FALSE(IN := Snapshot.OverallReady);
ASSERT_EQUAL(EXPECTED := REAL#0.0, ACTUAL := Snapshot.LeadBoilerLoad);
Room.Start();
Snapshot := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#70.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
ASSERT_TRUE(IN := Snapshot.OverallReady);
Snapshot := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := REAL#70.0, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := FALSE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Snapshot.ActiveAlarmCount);
END_TEST_PROGRAM

(* The supply-deviation alarm in simulated time, at the task's 100 ms: at 0 °C outside the
   setpoint is 70 °C. The supply falls from 70 to 40 °C at 1 s, returns to 70 °C at 10 s and falls
   again at 20 s; the 2 s filter carries the deviation above 15 K about 1.4 s after each fall and
   below 10 K about 2.2 s after the return. Two excursions raise two alarms of class 2. Catches an
   alarm per scan (dozens by 10 s) and a band that never clears (one alarm at 30 s). *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM BoilerStationDeviationAlarmClearsAndRaisesAgain
VAR
    Room : BoilerStation;
    Snapshot : BoilerStationStatus;
    Cycle : INT;
    Supply : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Room.Initialize();
    Room.Start();
END_IF;
IF ((Cycle > 10) AND (Cycle <= 100)) OR (Cycle > 200) THEN
    Supply := REAL#40.0;
ELSE
    Supply := REAL#70.0;
END_IF;
Snapshot := Room.Update(OutdoorTemp := REAL#0.0, SupplyTemp := Supply, ReturnTemp := REAL#45.0, GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#50.0);
IF Cycle = 100 THEN
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Snapshot.ActiveAlarmCount);
    ASSERT_EQUAL(EXPECTED := BYTE#2, ACTUAL := Snapshot.HighestAlarmClass);
END_IF;
IF Cycle = 300 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Snapshot.ActiveAlarmCount);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
