FUNCTION_BLOCK ChillerLoopModel
(* A simulated chilled-water loop, not a plant: called once per 100 ms scan, the return water
   settles in a first-order lag of 20 s towards 14 °C with the valve shut and towards 4 °C with it
   fully open. *)
VAR_INPUT
    ValvePercent : REAL;
END_VAR
VAR_OUTPUT
    ReturnTemperature : REAL := REAL#12.0;
END_VAR
VAR
    Settled : REAL;
END_VAR
Settled := REAL#14.0 - REAL#10.0 * LIMIT(REAL#0.0, ValvePercent, REAL#100.0) / REAL#100.0;
ReturnTemperature := ReturnTemperature + (Settled - ReturnTemperature) * REAL#0.1 / REAL#20.0;
END_FUNCTION_BLOCK

FUNCTION_BLOCK ChillerTemperatureControl
(* The chiller's control, called once per 100 ms scan: the return temperature, converted to kelvin
   for display, and a PI controller that drives the valve to hold it at 7 °C. *)
VAR_OUTPUT
    ReturnTemperatureCelsius : REAL;
    ReturnTemperatureKelvin : REAL;
    ValveCommandPercent : REAL;
END_VAR
VAR
    TemperatureConversion : TEMPERATURE;
    ChillerController : CTRL_PID;
    Loop : ChillerLoopModel;
END_VAR

ReturnTemperatureCelsius := Loop.ReturnTemperature;
TemperatureConversion(C := ReturnTemperatureCelsius);
ReturnTemperatureKelvin := TemperatureConversion.YK;
(* Cooling acts in reverse: CTRL_PID's error is the setpoint minus the temperature, so a negative
   gain opens the valve when the water is warmer than the 7 °C setpoint. *)
ChillerController(
    ACT := ReturnTemperatureCelsius,
    SET_POINT := REAL#7.0,
    SUP := REAL#0.0,
    OFS := REAL#0.0,
    M_I := REAL#0.0,
    MAN := FALSE,
    RST := FALSE,
    KP := REAL#-8.0,
    TN := REAL#20.0,
    TV := REAL#0.0,
    LL := REAL#0.0,
    LH := REAL#100.0
);
ValveCommandPercent := ChillerController.Y;
Loop(ValvePercent := ValveCommandPercent);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Chiller : ChillerTemperatureControl;
END_VAR

Chiller();
END_PROGRAM
