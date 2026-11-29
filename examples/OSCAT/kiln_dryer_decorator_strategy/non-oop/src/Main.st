(* The classic kiln dryer, one function block called once per 100 ms scan. A moisture reading
   outside 0 to 100 % is bad: the dryer keeps its last good value and reports the quality 0, where
   a good reading is 2. A good reading is smoothed with OSCAT's FT_PT1 over 1 s. The product
   selects the drying profile: softwood (1) heats 3 % per % of moisture above 12 %, up to 100 %,
   with the fans at 45 %; hardwood (2) heats 2 % per % above 8 %, up to 80 %, with the fans at
   30 %. *)
FUNCTION_BLOCK ClassicKilnDryer
VAR_INPUT
    ProductId : INT;
    RawMoisturePct : REAL;
END_VAR
VAR_OUTPUT
    HeatCommand : REAL;
    FanSpeed : REAL;
    ActiveProfileId : INT;
    Moisture : REAL;
    MoistureQuality : BYTE;
END_VAR
VAR
    MoistureFilter : FT_PT1;
END_VAR

IF RawMoisturePct < REAL#0.0 OR RawMoisturePct > REAL#100.0 THEN
    MoistureQuality := BYTE#0;
ELSE
    MoistureQuality := BYTE#2;
    MoistureFilter(in := RawMoisturePct, T := T#1s, K := REAL#1.0);
    Moisture := MoistureFilter.out;
END_IF;
IF ProductId = INT#2 THEN
    ActiveProfileId := INT#2;
    FanSpeed := REAL#30.0;
    HeatCommand := LIMIT(REAL#0.0, (Moisture - REAL#8.0) * REAL#2.0, REAL#80.0);
ELSE
    ActiveProfileId := INT#1;
    FanSpeed := REAL#45.0;
    HeatCommand := LIMIT(REAL#0.0, (Moisture - REAL#12.0) * REAL#3.0, REAL#100.0);
END_IF;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Dryer : ClassicKilnDryer;
    ProductId : INT := INT#1;
    MoisturePct : REAL;
    HeatCommand : REAL;
    FanSpeed : REAL;
END_VAR

Dryer(ProductId := ProductId, RawMoisturePct := MoisturePct);
HeatCommand := Dryer.HeatCommand;
FanSpeed := Dryer.FanSpeed;
END_PROGRAM
