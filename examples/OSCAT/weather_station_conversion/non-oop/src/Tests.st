(* The conversions against values worked out by hand. MS_TO_BFT rounds (v * 1.196172)^(2/3), the
   empirical Beaufort formula (v / 0.836)^(2/3): 0.2 m/s gives 0.39, force 0, calm; 10 m/s gives
   5.23, force 5, a fresh breeze (8.0 to 10.7 m/s on the Beaufort scale); 32.7 m/s gives 11.52,
   force 12, a hurricane. DEG_TO_DIR with three digits names sixteen points, 22.5 degrees each:
   90 is E, 225 is SW and 350 rounds to N; with one digit, four points, 100 is E. The test used to
   compare each function with itself. Catches a wrong Beaufort factor, a truncation instead of
   rounding, and a wrong number of compass points. *)
TEST_PROGRAM WeatherStationConversionClassicConvertsWindData
VAR
    ConstantsReady : BOOL;
END_VAR

ConstantsReady := OSCAT_BASIC_Constants();
ASSERT_TRUE(IN := ConstantsReady);
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := MS_TO_BFT(MS := REAL#0.2));
ASSERT_EQUAL(EXPECTED := INT#5, ACTUAL := MS_TO_BFT(MS := REAL#10.0));
ASSERT_EQUAL(EXPECTED := INT#12, ACTUAL := MS_TO_BFT(MS := REAL#32.7));
ASSERT_EQUAL(EXPECTED := 'E', ACTUAL := DEG_TO_DIR(DEG := INT#90, N := INT#3, L := INT#1));
ASSERT_EQUAL(EXPECTED := 'SW', ACTUAL := DEG_TO_DIR(DEG := INT#225, N := INT#3, L := INT#1));
ASSERT_EQUAL(EXPECTED := 'N', ACTUAL := DEG_TO_DIR(DEG := INT#350, N := INT#3, L := INT#1));
ASSERT_EQUAL(EXPECTED := 'E', ACTUAL := DEG_TO_DIR(DEG := INT#100, N := INT#1, L := INT#1));
END_TEST_PROGRAM
