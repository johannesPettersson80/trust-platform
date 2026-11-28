TEST_PROGRAM ColdStoreMediatorPrioritizesFreezerDemand
VAR
    Plant : ColdStorePlant;
END_VAR

Plant.Initialize();
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Plant.Update(Freezer1Temp := REAL#-20.0, Freezer1Door := FALSE, Freezer2Temp := REAL#-20.0, Freezer2Door := FALSE, Chiller1Temp := REAL#4.0, Chiller1Door := FALSE, Chiller2Temp := REAL#1.0, Chiller2Door := FALSE));
ASSERT_EQUAL(EXPECTED := INT#4, ACTUAL := Plant.FreezerDemand);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Plant.ChillerDemand);
END_TEST_PROGRAM

TEST_PROGRAM ColdStoreObserverPublishesDoorAlarmToSubscribers
VAR
    Plant : ColdStorePlant;
END_VAR

Plant.Initialize();
Plant.Update(Freezer1Temp := REAL#-10.0, Freezer1Door := TRUE, Freezer2Temp := REAL#-25.0, Freezer2Door := FALSE, Chiller1Temp := REAL#2.0, Chiller1Door := FALSE, Chiller2Temp := REAL#2.0, Chiller2Door := FALSE);
ASSERT_TRUE(IN := Plant.AlarmCount > INT#0);
ASSERT_TRUE(IN := Plant.MqttPublishReady);
ASSERT_TRUE(IN := Plant.MaintenanceWorkItems > INT#0);
END_TEST_PROGRAM

(* The plant's alarm count is the rooms in alarm now, with every room at its setpoint so that only
   doors alarm: none, one with freezer 1's door open, still one when freezer 1's door shuts and
   freezer 2's opens, and none when both are shut. Catches a count that sticks after a door shuts
   or adds up across scans. *)
TEST_PROGRAM ColdStorePlantTracksDemandsAndAlarmsAcrossScans
VAR
    Plant : ColdStorePlant;
END_VAR

Plant.Initialize();
Plant.Update(Freezer1Temp := REAL#-25.0, Freezer1Door := FALSE, Freezer2Temp := REAL#-25.0, Freezer2Door := FALSE, Chiller1Temp := REAL#2.0, Chiller1Door := FALSE, Chiller2Temp := REAL#2.0, Chiller2Door := FALSE);
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Plant.AlarmCount);
Plant.Update(Freezer1Temp := REAL#-25.0, Freezer1Door := TRUE, Freezer2Temp := REAL#-25.0, Freezer2Door := FALSE, Chiller1Temp := REAL#2.0, Chiller1Door := FALSE, Chiller2Temp := REAL#2.0, Chiller2Door := FALSE);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Plant.AlarmCount);
Plant.Update(Freezer1Temp := REAL#-25.0, Freezer1Door := FALSE, Freezer2Temp := REAL#-25.0, Freezer2Door := TRUE, Chiller1Temp := REAL#2.0, Chiller1Door := FALSE, Chiller2Temp := REAL#2.0, Chiller2Door := FALSE);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Plant.AlarmCount);
Plant.Update(Freezer1Temp := REAL#-25.0, Freezer1Door := FALSE, Freezer2Temp := REAL#-25.0, Freezer2Door := FALSE, Chiller1Temp := REAL#2.0, Chiller1Door := FALSE, Chiller2Temp := REAL#2.0, Chiller2Door := FALSE);
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Plant.AlarmCount);
END_TEST_PROGRAM

(* Mediator: freezer demand prioritized over chiller demand. *)
TEST_PROGRAM ColdStoreMediatorPrioritizesFreezersWhenBothDemand
VAR
    Plant : ColdStorePlant;
END_VAR
Plant.Initialize();
(* All rooms warm -> both freezers AND chillers demand cooling.
   Freezer demand should be prioritized. *)
Plant.Update(Freezer1Temp := REAL#-10.0, Freezer1Door := FALSE, Freezer2Temp := REAL#-10.0, Freezer2Door := FALSE, Chiller1Temp := REAL#5.0, Chiller1Door := FALSE, Chiller2Temp := REAL#5.0, Chiller2Door := FALSE);
ASSERT_TRUE(IN := Plant.FreezerDemand >= Plant.ChillerDemand);
END_TEST_PROGRAM

(* All rooms cold -> no demand at all. *)
TEST_PROGRAM ColdStoreNoDemandWhenAllRoomsAtSetpoint
VAR
    Plant : ColdStorePlant;
END_VAR
Plant.Initialize();
Plant.Update(Freezer1Temp := REAL#-25.0, Freezer1Door := FALSE, Freezer2Temp := REAL#-25.0, Freezer2Door := FALSE, Chiller1Temp := REAL#0.0, Chiller1Door := FALSE, Chiller2Temp := REAL#0.0, Chiller2Door := FALSE);
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Plant.FreezerDemand);
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Plant.ChillerDemand);
END_TEST_PROGRAM

(* One maintenance work item for each alarm of a cluster, however long it lasts, with every room at
   its setpoint: freezer 1's door opens (1), stays open (1), shuts (1) and opens again (2); then it
   shuts as chiller 1's door opens, a chiller alarm (3). Catches an alarm published in every scan,
   which would add a work item per scan. *)
TEST_PROGRAM ColdStoreMaintenanceStackGrowsWithDoorEvents
VAR
    Plant : ColdStorePlant;
END_VAR
Plant.Initialize();
Plant.Update(Freezer1Temp := REAL#-25.0, Freezer1Door := TRUE, Freezer2Temp := REAL#-25.0, Freezer2Door := FALSE, Chiller1Temp := REAL#2.0, Chiller1Door := FALSE, Chiller2Temp := REAL#2.0, Chiller2Door := FALSE);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Plant.MaintenanceWorkItems);
Plant.Update(Freezer1Temp := REAL#-25.0, Freezer1Door := TRUE, Freezer2Temp := REAL#-25.0, Freezer2Door := FALSE, Chiller1Temp := REAL#2.0, Chiller1Door := FALSE, Chiller2Temp := REAL#2.0, Chiller2Door := FALSE);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Plant.MaintenanceWorkItems);
Plant.Update(Freezer1Temp := REAL#-25.0, Freezer1Door := FALSE, Freezer2Temp := REAL#-25.0, Freezer2Door := FALSE, Chiller1Temp := REAL#2.0, Chiller1Door := FALSE, Chiller2Temp := REAL#2.0, Chiller2Door := FALSE);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Plant.MaintenanceWorkItems);
Plant.Update(Freezer1Temp := REAL#-25.0, Freezer1Door := TRUE, Freezer2Temp := REAL#-25.0, Freezer2Door := FALSE, Chiller1Temp := REAL#2.0, Chiller1Door := FALSE, Chiller2Temp := REAL#2.0, Chiller2Door := FALSE);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Plant.MaintenanceWorkItems);
Plant.Update(Freezer1Temp := REAL#-25.0, Freezer1Door := FALSE, Freezer2Temp := REAL#-25.0, Freezer2Door := FALSE, Chiller1Temp := REAL#2.0, Chiller1Door := TRUE, Chiller2Temp := REAL#2.0, Chiller2Door := FALSE);
ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Plant.MaintenanceWorkItems);
END_TEST_PROGRAM

(* Multiple simultaneous door alarms. *)
TEST_PROGRAM ColdStoreMultipleSimultaneousDoorAlarms
VAR
    Plant : ColdStorePlant;
END_VAR
Plant.Initialize();
(* All four rooms with doors open at once *)
Plant.Update(Freezer1Temp := REAL#-25.0, Freezer1Door := TRUE, Freezer2Temp := REAL#-25.0, Freezer2Door := TRUE, Chiller1Temp := REAL#2.0, Chiller1Door := TRUE, Chiller2Temp := REAL#2.0, Chiller2Door := TRUE);
ASSERT_TRUE(IN := Plant.AlarmCount >= INT#1);
ASSERT_TRUE(IN := Plant.MaintenanceWorkItems >= INT#1);
ASSERT_TRUE(IN := Plant.MqttPublishReady);
END_TEST_PROGRAM
