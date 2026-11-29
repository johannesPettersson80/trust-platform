(* The classic quality decision of a tunnel washer, one function block called once per 100 ms scan.
   When a batch is done, on the rising edge of BatchDone, it decides once what happens to the batch,
   in this order: a clean batch, soil at most 70 % and rinse water at most 1.5 mS/cm, is released
   (1); heavy soil with weak detergent, below 3 mS/cm, is washed again with a detergent dose (2); a
   dirty rinse gets an extended rinse (3); what is left, heavy soil although the detergent is
   strong, is held for an operator if one is available (4), and rejected if not (5). The decision
   holds until the next batch, and each batch counts once. *)
FUNCTION_BLOCK ClassicWasherQuality
VAR_INPUT
    BatchDone : BOOL;
    SoilLevel : REAL;
    Conductivity : REAL;
    RinseConductivity : REAL;
    OperatorAvailable : BOOL;
END_VAR
VAR_OUTPUT
    Decision : INT;
    Released : UDINT;
    Dosed : UDINT;
    Rinsed : UDINT;
    Held : UDINT;
    Rejected : UDINT;
END_VAR
VAR
    BatchEdge : R_TRIG;
END_VAR

BatchEdge(CLK := BatchDone);
IF BatchEdge.Q THEN
    IF SoilLevel <= REAL#70.0 AND RinseConductivity <= REAL#1.5 THEN
        Decision := INT#1;
        Released := Released + UDINT#1;
    ELSIF SoilLevel > REAL#70.0 AND Conductivity < REAL#3.0 THEN
        Decision := INT#2;
        Dosed := Dosed + UDINT#1;
    ELSIF RinseConductivity > REAL#1.5 THEN
        Decision := INT#3;
        Rinsed := Rinsed + UDINT#1;
    ELSIF OperatorAvailable THEN
        Decision := INT#4;
        Held := Held + UDINT#1;
    ELSE
        Decision := INT#5;
        Rejected := Rejected + UDINT#1;
    END_IF;
END_IF;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Washer : ClassicWasherQuality;
    BatchDone : BOOL;
    SoilLevel : REAL;
    Conductivity : REAL;
    RinseConductivity : REAL;
    OperatorAvailable : BOOL;
    Decision : INT;
END_VAR

Washer(BatchDone := BatchDone, SoilLevel := SoilLevel, Conductivity := Conductivity, RinseConductivity := RinseConductivity,
       OperatorAvailable := OperatorAvailable);
Decision := Washer.Decision;
END_PROGRAM
