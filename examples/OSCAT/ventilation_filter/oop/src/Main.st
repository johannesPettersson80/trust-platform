(* The ventilation program: the OSCAT OOP library's Pt1Filter smooths the intake and the exhaust
   airflow, each with a time constant of 1 s. The exhaust transmitter reports half the airflow, so
   its filter's gain of 2 gives the exhaust airflow in the same unit, m3/s. The filters are set up
   once, in the first scan. *)
PROGRAM Main
VAR
    IntakeFilter : Pt1Filter;
    ExhaustFilter : Pt1Filter;
    Configured : BOOL;
    RawAirflow : REAL := REAL#10.0;
    IntakeAirflow : REAL;
    ExhaustAirflow : REAL;
END_VAR

IF NOT Configured THEN
    IntakeFilter.Initialize();
    ExhaustFilter.Initialize();
    IntakeFilter.Configure(TimeConstant := T#1s, Gain := REAL#1.0);
    ExhaustFilter.Configure(TimeConstant := T#1s, Gain := REAL#2.0);
    Configured := TRUE;
END_IF;
IntakeAirflow := IntakeFilter.Update(Sample := RawAirflow);
ExhaustAirflow := ExhaustFilter.Update(Sample := RawAirflow);
END_PROGRAM
