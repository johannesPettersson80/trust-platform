TEST_PROGRAM EnergyNormalizationClassicUsesConversionBlocks
VAR
    EnergyConversion : ENERGY;
    SpeedConversion : SPEED;
END_VAR

EnergyConversion(J := REAL#3600.0);
SpeedConversion(ms := REAL#10.0);

ASSERT_NEAR(EXPECTED := REAL#1.0, ACTUAL := EnergyConversion.YWh, DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#36.0, ACTUAL := SpeedConversion.Ykmh, DELTA := REAL#0.001);
END_TEST_PROGRAM

(* One call of each block gives every unit of its family: 3600 J are 3600 J, 1 Wh and
   3600 / 4.1868 = 859.85 cal (the International Table calorie); 10 m/s are 36 km/h,
   10 x 1.94384 = 19.44 knots and 10 x 2.23694 = 22.37 mph. Catches an output left at 0 and a
   wrong factor. *)
TEST_PROGRAM EnergyNormalizationClassicGivesEveryUnitOfOneCall
VAR
    EnergyConversion : ENERGY;
    SpeedConversion : SPEED;
END_VAR

EnergyConversion(J := REAL#3600.0, C := REAL#0.0, Wh := REAL#0.0);
ASSERT_NEAR(EXPECTED := REAL#3600.0, ACTUAL := EnergyConversion.YJ, DELTA := REAL#0.01);
ASSERT_NEAR(EXPECTED := REAL#859.85, ACTUAL := EnergyConversion.YC, DELTA := REAL#0.01);
SpeedConversion(ms := REAL#10.0);
ASSERT_NEAR(EXPECTED := REAL#19.44, ACTUAL := SpeedConversion.Ykn, DELTA := REAL#0.01);
ASSERT_NEAR(EXPECTED := REAL#22.37, ACTUAL := SpeedConversion.Ymh, DELTA := REAL#0.01);
END_TEST_PROGRAM
