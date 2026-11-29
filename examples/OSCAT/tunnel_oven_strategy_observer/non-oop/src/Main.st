(* The classic tunnel oven, one function block called once per 100 ms scan for one baking zone.
   The product selects the profile: bread (1) bakes at 185 °C with the conveyor at 35 %, pizza (2)
   at 235 °C with the conveyor at 55 %. OSCAT's CTRL_PID heats the zone to the profile's setpoint
   (KP 2 % per K, TN 30 s). The overtemperature switch cuts the heat while it is open, and each
   time it opens counts as one event. *)
FUNCTION_BLOCK ClassicTunnelOven
VAR_INPUT
    ProductId : INT;
    ZoneTemp : REAL;
    Overtemp : BOOL;
END_VAR
VAR_OUTPUT
    HeatCommand : REAL;
    ConveyorSpeed : REAL;
    ActiveProfileId : INT;
    Setpoint : REAL;
    OvertempEvents : INT;
END_VAR
VAR
    ZoneControl : CTRL_PID;
    OvertempEdge : R_TRIG;
END_VAR

IF ProductId = INT#2 THEN
    ActiveProfileId := INT#2;
    Setpoint := REAL#235.0;
    ConveyorSpeed := REAL#55.0;
ELSE
    ActiveProfileId := INT#1;
    Setpoint := REAL#185.0;
    ConveyorSpeed := REAL#35.0;
END_IF;
ZoneControl(ACT := ZoneTemp, SET_POINT := Setpoint, SUP := REAL#0.0, OFS := REAL#0.0, M_I := REAL#0.0, MAN := FALSE,
            RST := FALSE, KP := REAL#2.0, TN := REAL#30.0, TV := REAL#0.0, LL := REAL#0.0, LH := REAL#100.0);
HeatCommand := ZoneControl.Y;
IF Overtemp THEN
    HeatCommand := REAL#0.0;
END_IF;
OvertempEdge(CLK := Overtemp);
IF OvertempEdge.Q THEN
    OvertempEvents := OvertempEvents + INT#1;
END_IF;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Oven : ClassicTunnelOven;
    ProductId : INT := INT#1;
    ZoneTemp : REAL;
    Overtemp : BOOL;
    HeatCommand : REAL;
    ConveyorSpeed : REAL;
END_VAR

Oven(ProductId := ProductId, ZoneTemp := ZoneTemp, Overtemp := Overtemp);
HeatCommand := Oven.HeatCommand;
ConveyorSpeed := Oven.ConveyorSpeed;
END_PROGRAM
