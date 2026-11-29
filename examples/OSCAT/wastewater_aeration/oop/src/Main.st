(* The aeration control: the basin needs air while its dissolved oxygen is low. The OSCAT OOP
   library's HysteresisSwitch watches for high oxygen, on above 2 mg/l and off below 1 mg/l, and the
   demand is its opposite; while there is demand, its PulseGenerator runs the blower 2 s on and 3 s
   off, starting with the pause. *)
FUNCTION_BLOCK AerationControl
VAR
    OxygenHigh : HysteresisSwitch;
    AerationPulse : PulseGenerator;
    DemandValue : BOOL;
    BlowerValue : BOOL;
END_VAR

METHOD PUBLIC Initialize
VAR
    OxygenBand : RealRange;
END_VAR
OxygenBand.Low := REAL#1.0;
OxygenBand.High := REAL#2.0;
OxygenHigh.Initialize();
OxygenHigh.SetLimits(Limits := OxygenBand);
AerationPulse.Initialize();
AerationPulse.Configure(HighTime := T#2s, LowTime := T#3s);
END_METHOD

METHOD PUBLIC Update : BOOL
VAR_INPUT
    DissolvedOxygen : REAL;
END_VAR
DemandValue := NOT OxygenHigh.Update(MeasuredValue := DissolvedOxygen);
AerationPulse.SetEnabled(Enabled := DemandValue);
BlowerValue := AerationPulse.Update();
Update := BlowerValue;
END_METHOD

PUBLIC PROPERTY OxygenDemand : BOOL
GET
    OxygenDemand := DemandValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY BlowerCommand : BOOL
GET
    BlowerCommand := BlowerValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The basin's program: it sets the aeration up in its first scan and passes it the dissolved oxygen
   in every scan. *)
PROGRAM Main
VAR
    Aeration : AerationControl;
    Configured : BOOL;
    DissolvedOxygen : REAL := REAL#1.5;
    OxygenDemand : BOOL;
    BlowerCommand : BOOL;
END_VAR

IF NOT Configured THEN
    Aeration.Initialize();
    Configured := TRUE;
END_IF;
BlowerCommand := Aeration.Update(DissolvedOxygen := DissolvedOxygen);
OxygenDemand := Aeration.OxygenDemand;
END_PROGRAM
