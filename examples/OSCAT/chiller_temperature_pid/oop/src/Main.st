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
(* The chiller's control, composed of the OSCAT OOP library's UnitConverter and PidController: the
   return temperature, converted to kelvin for display, and a PI controller that drives the valve
   to hold it at 7 °C. *)
VAR
    Converter : UnitConverter;
    Controller : PidController;
    Loop : ChillerLoopModel;
    ReturnTemperatureCelsiusValue : REAL;
    ReturnTemperatureKelvinValue : REAL;
    ValveCommandPercentValue : REAL;
END_VAR

METHOD PUBLIC Initialize
VAR
    Limits : RealRange;
    Gains : PidGains;
END_VAR
Converter.Initialize();
Limits.Low := REAL#0.0;
Limits.High := REAL#100.0;
(* Cooling acts in reverse: the controller's error is the target minus the temperature, so a
   negative gain opens the valve when the water is warmer than the target. *)
Gains.Kp := REAL#-8.0;
Gains.Tn := REAL#20.0;
Gains.Tv := REAL#0.0;
Controller.Initialize();
Controller.Configure(
    Gains := Gains,
    Limits := Limits,
    SupervisionBand := REAL#0.0,
    Offset := REAL#0.0
);
END_METHOD

METHOD PUBLIC Update
ReturnTemperatureCelsiusValue := Loop.ReturnTemperature;
ReturnTemperatureKelvinValue := Converter.KelvinFromCelsius(Celsius := ReturnTemperatureCelsiusValue);
ValveCommandPercentValue := Controller.Update(Actual := ReturnTemperatureCelsiusValue, Target := REAL#7.0);
Loop(ValvePercent := ValveCommandPercentValue);
END_METHOD

PUBLIC PROPERTY ReturnTemperatureCelsius : REAL
GET
    ReturnTemperatureCelsius := ReturnTemperatureCelsiusValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY ReturnTemperatureKelvin : REAL
GET
    ReturnTemperatureKelvin := ReturnTemperatureKelvinValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY ValveCommandPercent : REAL
GET
    ValveCommandPercent := ValveCommandPercentValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Main sets the chiller's control up once and runs it every scan. *)
PROGRAM Main
VAR
    Chiller : ChillerTemperatureControl;
    Initialized : BOOL;
END_VAR

IF NOT Initialized THEN
    Chiller.Initialize();
    Initialized := TRUE;
END_IF;
Chiller.Update();
END_PROGRAM
