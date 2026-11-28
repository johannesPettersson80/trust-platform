(* The ventilation program: OSCAT's FT_PT1 smooths the intake and the exhaust airflow, each with a
   time constant of 1 s. The exhaust transmitter reports half the airflow, so its filter's gain of 2
   gives the exhaust airflow in the same unit, m3/s. *)
PROGRAM Main
VAR
    IntakeFilter : FT_PT1;
    ExhaustFilter : FT_PT1;
    RawAirflow : REAL := REAL#10.0;
    IntakeAirflow : REAL;
    ExhaustAirflow : REAL;
END_VAR

IntakeFilter(in := RawAirflow, T := T#1s, K := REAL#1.0);
ExhaustFilter(in := RawAirflow, T := T#1s, K := REAL#2.0);
IntakeAirflow := IntakeFilter.out;
ExhaustAirflow := ExhaustFilter.out;
END_PROGRAM
