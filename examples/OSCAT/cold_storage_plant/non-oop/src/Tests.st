TEST_PROGRAM ClassicColdStoreCalculatesDemandInline
VAR
    Plant : ClassicColdStorePlant;
END_VAR

ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Plant.Update(Freezer1Temp := REAL#-20.0, Freezer1Door := FALSE, Freezer2Temp := REAL#-20.0, Freezer2Door := FALSE, Chiller1Temp := REAL#4.0, Chiller1Door := FALSE, Chiller2Temp := REAL#1.0, Chiller2Door := FALSE));
ASSERT_EQUAL(EXPECTED := INT#4, ACTUAL := Plant.FreezerDemand);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Plant.ChillerDemand);
END_TEST_PROGRAM

TEST_PROGRAM ClassicColdStoreCountsTheRoomsInAlarm
(* The alarm count is the rooms in alarm now: none with every room at its setpoint and its door
   shut; one with freezer 2's door open; two when freezer 1 also warms to -18 °C, above -20 °C;
   three with chiller 1 at 8 °C, above 7 °C; none again when all are back. *)
VAR
    Plant : ClassicColdStorePlant;
END_VAR

Plant.Update(Freezer1Temp := REAL#-25.0, Freezer1Door := FALSE, Freezer2Temp := REAL#-25.0, Freezer2Door := FALSE, Chiller1Temp := REAL#2.0, Chiller1Door := FALSE, Chiller2Temp := REAL#2.0, Chiller2Door := FALSE);
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Plant.AlarmCount);
Plant.Update(Freezer1Temp := REAL#-25.0, Freezer1Door := FALSE, Freezer2Temp := REAL#-25.0, Freezer2Door := TRUE, Chiller1Temp := REAL#2.0, Chiller1Door := FALSE, Chiller2Temp := REAL#2.0, Chiller2Door := FALSE);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Plant.AlarmCount);
Plant.Update(Freezer1Temp := REAL#-18.0, Freezer1Door := FALSE, Freezer2Temp := REAL#-25.0, Freezer2Door := TRUE, Chiller1Temp := REAL#2.0, Chiller1Door := FALSE, Chiller2Temp := REAL#2.0, Chiller2Door := FALSE);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Plant.AlarmCount);
Plant.Update(Freezer1Temp := REAL#-18.0, Freezer1Door := FALSE, Freezer2Temp := REAL#-25.0, Freezer2Door := TRUE, Chiller1Temp := REAL#8.0, Chiller1Door := FALSE, Chiller2Temp := REAL#2.0, Chiller2Door := FALSE);
ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Plant.AlarmCount);
Plant.Update(Freezer1Temp := REAL#-25.0, Freezer1Door := FALSE, Freezer2Temp := REAL#-25.0, Freezer2Door := FALSE, Chiller1Temp := REAL#2.0, Chiller1Door := FALSE, Chiller2Temp := REAL#2.0, Chiller2Door := FALSE);
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Plant.AlarmCount);
END_TEST_PROGRAM
