TEST_PROGRAM ClassicBoilerRoomSelectsLeadAndLagInline
(* Boiler 2 has fewer running hours (3900 against 4200), so it leads; a demand of 80 % is above
   the 60 % at which the lag boiler joins. *)
VAR
    Room : ClassicBoilerRoom;
    Snapshot : ClassicBoilerRoomStatus;
END_VAR

Room.Initialize();
Room.Start();
Snapshot := Room.Update(GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Snapshot.LeadBoilerId);
ASSERT_TRUE(IN := Snapshot.LagBoilerActive);
END_TEST_PROGRAM

TEST_PROGRAM ClassicBoilerRoomCountsOneAlarmPerTripAndStaysStopped
(* A gas pressure fault over two scans counts one alarm and stops the room; when the pressure
   returns the room stays stopped until a new Start, and a low water fault then counts the second
   alarm. *)
VAR
    Room : ClassicBoilerRoom;
    Snapshot : ClassicBoilerRoomStatus;
END_VAR

Room.Initialize();
Room.Start();
Snapshot := Room.Update(GasPressureOk := FALSE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
Snapshot := Room.Update(GasPressureOk := FALSE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Snapshot.ActiveAlarmCount);
Snapshot := Room.Update(GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
ASSERT_EQUAL(EXPECTED := REAL#0.0, ACTUAL := Snapshot.LeadBoilerLoad);
ASSERT_FALSE(IN := Snapshot.LagBoilerActive);
Room.Start();
Snapshot := Room.Update(GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
ASSERT_EQUAL(EXPECTED := REAL#80.0, ACTUAL := Snapshot.LeadBoilerLoad);
Snapshot := Room.Update(GasPressureOk := TRUE, LowWaterOk := FALSE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Snapshot.ActiveAlarmCount);
END_TEST_PROGRAM
