(* The emptiest of the ready silos, those that ask for material and are not full; a tie goes to the
   lower number, and 0 means none. *)
FUNCTION EmptiestSilo : INT
VAR_INPUT
    Ready1 : BOOL;
    Ready2 : BOOL;
    Ready3 : BOOL;
    Level1 : REAL;
    Level2 : REAL;
    Level3 : REAL;
END_VAR
VAR
    Lowest : REAL;
END_VAR

EmptiestSilo := INT#0;
IF Ready1 THEN
    EmptiestSilo := INT#1;
    Lowest := Level1;
END_IF;
IF Ready2 AND (EmptiestSilo = INT#0 OR Level2 < Lowest) THEN
    EmptiestSilo := INT#2;
    Lowest := Level2;
END_IF;
IF Ready3 AND (EmptiestSilo = INT#0 OR Level3 < Lowest) THEN
    EmptiestSilo := INT#3;
END_IF;
END_FUNCTION

(* The classic silo loader, one function block called once per 100 ms scan: one blower and one
   feeder convey material through a diverter to one of three silos. A silo is full above 90 % and
   ready again below 85 %, OSCAT's HYST. When nothing is conveying, the emptiest ready silo gets the
   route: its diverter, the blower and the feeder. When it is full or no longer asks, the feeder
   stops and the blower purges the line for 10 s with the diverter still set; only then is the
   route free for the next silo, so that no diverter moves with material in the line. *)
FUNCTION_BLOCK ClassicSiloLoader
VAR_INPUT
    Request1 : BOOL;
    Request2 : BOOL;
    Request3 : BOOL;
    Level1 : REAL;
    Level2 : REAL;
    Level3 : REAL;
END_VAR
VAR_OUTPUT
    ActiveSilo : INT;
    Purging : BOOL;
    BlowerRun : BOOL;
    FeederRun : BOOL;
    Diverter1 : BOOL;
    Diverter2 : BOOL;
    Diverter3 : BOOL;
END_VAR
VAR
    Full1 : HYST;
    Full2 : HYST;
    Full3 : HYST;
    Purge : TON;
    StillWanted : BOOL;
END_VAR

Full1(In := Level1, HIGH_LIMIT := REAL#90.0, LOW_LIMIT := REAL#85.0);
Full2(In := Level2, HIGH_LIMIT := REAL#90.0, LOW_LIMIT := REAL#85.0);
Full3(In := Level3, HIGH_LIMIT := REAL#90.0, LOW_LIMIT := REAL#85.0);
IF ActiveSilo <> INT#0 AND NOT Purging THEN
    CASE ActiveSilo OF
        1: StillWanted := Request1 AND NOT Full1.Q;
        2: StillWanted := Request2 AND NOT Full2.Q;
        3: StillWanted := Request3 AND NOT Full3.Q;
    END_CASE;
    IF NOT StillWanted THEN
        Purging := TRUE;
    END_IF;
END_IF;
Purge(IN := Purging, PT := T#10s);
IF Purge.Q THEN
    Purging := FALSE;
    ActiveSilo := INT#0;
END_IF;
IF ActiveSilo = INT#0 THEN
    ActiveSilo := EmptiestSilo(Request1 AND NOT Full1.Q, Request2 AND NOT Full2.Q, Request3 AND NOT Full3.Q,
                               Level1, Level2, Level3);
END_IF;
BlowerRun := ActiveSilo <> INT#0;
FeederRun := ActiveSilo <> INT#0 AND NOT Purging;
Diverter1 := ActiveSilo = INT#1;
Diverter2 := ActiveSilo = INT#2;
Diverter3 := ActiveSilo = INT#3;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Loader : ClassicSiloLoader;
    Request1 : BOOL;
    Request2 : BOOL;
    Request3 : BOOL;
    Level1 : REAL;
    Level2 : REAL;
    Level3 : REAL;
END_VAR

Loader(Request1 := Request1, Request2 := Request2, Request3 := Request3, Level1 := Level1, Level2 := Level2,
       Level3 := Level3);
END_PROGRAM
