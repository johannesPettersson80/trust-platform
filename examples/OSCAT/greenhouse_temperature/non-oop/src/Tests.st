TEST_PROGRAM GreenhouseTemperatureClassicConvertsAndRequestsVentilation
VAR
    TemperatureConversion : TEMPERATURE;
    VentilationSwitch : HYST;
END_VAR

TemperatureConversion(C := REAL#29.0);
VentilationSwitch(In := REAL#29.0, HIGH_LIMIT := REAL#28.0, LOW_LIMIT := REAL#18.0);

ASSERT_NEAR(EXPECTED := REAL#302.15, ACTUAL := TemperatureConversion.YK, DELTA := REAL#0.01);
ASSERT_TRUE(IN := VentilationSwitch.Q);
END_TEST_PROGRAM

(* The ventilation request through a day: HYST turns it on above 28 C and off below 18 C and keeps
   it in between, so 22 C and 19 C keep it on after 28.5 C, as 22 C kept it off before. Catches a
   switch without its band, which would turn off again at 22 C. *)
TEST_PROGRAM GreenhouseClassicVentilationHoldsAcrossTheBand
VAR
    VentilationSwitch : HYST;
END_VAR

VentilationSwitch(In := REAL#17.0, HIGH_LIMIT := REAL#28.0, LOW_LIMIT := REAL#18.0);
ASSERT_FALSE(IN := VentilationSwitch.Q);
VentilationSwitch(In := REAL#22.0, HIGH_LIMIT := REAL#28.0, LOW_LIMIT := REAL#18.0);
ASSERT_FALSE(IN := VentilationSwitch.Q);
ASSERT_TRUE(IN := VentilationSwitch.WIN);
VentilationSwitch(In := REAL#28.5, HIGH_LIMIT := REAL#28.0, LOW_LIMIT := REAL#18.0);
ASSERT_TRUE(IN := VentilationSwitch.Q);
ASSERT_FALSE(IN := VentilationSwitch.WIN);
VentilationSwitch(In := REAL#22.0, HIGH_LIMIT := REAL#28.0, LOW_LIMIT := REAL#18.0);
ASSERT_TRUE(IN := VentilationSwitch.Q);
VentilationSwitch(In := REAL#19.0, HIGH_LIMIT := REAL#28.0, LOW_LIMIT := REAL#18.0);
ASSERT_TRUE(IN := VentilationSwitch.Q);
VentilationSwitch(In := REAL#17.5, HIGH_LIMIT := REAL#28.0, LOW_LIMIT := REAL#18.0);
ASSERT_FALSE(IN := VentilationSwitch.Q);
END_TEST_PROGRAM
