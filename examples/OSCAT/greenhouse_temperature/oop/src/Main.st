(* The greenhouse program: it converts the zone temperature for the operator panel and requests
   ventilation above 28 C until the temperature falls below 18 C. The components are set up once,
   in the first scan. *)
PROGRAM Main
VAR
    Converter : UnitConverter;
    VentilationSwitch : HysteresisSwitch;
    Limits : RealRange;
    Configured : BOOL;
    TemperatureCelsius : REAL := REAL#29.0;
    TemperatureKelvin : REAL;
    TemperatureFahrenheit : REAL;
    VentilationRequest : BOOL;
END_VAR

IF NOT Configured THEN
    Converter.Initialize();
    Limits.Low := REAL#18.0;
    Limits.High := REAL#28.0;
    VentilationSwitch.Initialize();
    VentilationSwitch.SetLimits(Limits := Limits);
    Configured := TRUE;
END_IF;
TemperatureKelvin := Converter.KelvinFromCelsius(Celsius := TemperatureCelsius);
TemperatureFahrenheit := Converter.FahrenheitFromCelsius(Celsius := TemperatureCelsius);
VentilationRequest := VentilationSwitch.Update(MeasuredValue := TemperatureCelsius);
END_PROGRAM
