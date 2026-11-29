(* The classic aeration control: one function block. The basin needs air while its dissolved oxygen
   is low: OSCAT's HYST watches for high oxygen, on above 2 mg/l and off below 1 mg/l, and the demand
   is its opposite, on below 1 mg/l until the oxygen is back above 2 mg/l. While there is demand,
   GEN_PULSE runs the blower 2 s on and 3 s off, starting with the pause. *)
FUNCTION_BLOCK ClassicAerationControl
VAR_INPUT
    DissolvedOxygen : REAL;
END_VAR
VAR_OUTPUT
    OxygenDemand : BOOL;
    BlowerCommand : BOOL;
END_VAR
VAR
    OxygenHigh : HYST;
    AerationPulse : GEN_PULSE;
END_VAR

OxygenHigh(In := DissolvedOxygen, HIGH_LIMIT := REAL#2.0, LOW_LIMIT := REAL#1.0);
OxygenDemand := NOT OxygenHigh.Q;
AerationPulse(ENQ := OxygenDemand, PTH := T#2s, PTL := T#3s);
BlowerCommand := AerationPulse.Q;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Aeration : ClassicAerationControl;
    DissolvedOxygen : REAL := REAL#1.5;
    OxygenDemand : BOOL;
    BlowerCommand : BOOL;
END_VAR

Aeration(DissolvedOxygen := DissolvedOxygen);
OxygenDemand := Aeration.OxygenDemand;
BlowerCommand := Aeration.BlowerCommand;
END_PROGRAM
