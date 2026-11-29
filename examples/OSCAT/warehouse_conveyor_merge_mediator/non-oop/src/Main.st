(* Whether lane Lane (1 to 3) has a carton waiting and is not jammed; FALSE for any other number. *)
FUNCTION LaneReady : BOOL
VAR_INPUT
    Lane : INT;
    Waiting1 : BOOL;
    Waiting2 : BOOL;
    Waiting3 : BOOL;
    Jam1 : BOOL;
    Jam2 : BOOL;
    Jam3 : BOOL;
END_VAR

CASE Lane OF
    1: LaneReady := Waiting1 AND NOT Jam1;
    2: LaneReady := Waiting2 AND NOT Jam2;
    3: LaneReady := Waiting3 AND NOT Jam3;
ELSE
    LaneReady := FALSE;
END_CASE;
END_FUNCTION

(* The classic merge of three infeed lanes onto one outfeed, one function block called once per
   50 ms scan. A grant lets one carton go: it holds until the carton has passed the photo-eye
   after the merge, so that no carton is cut off. After a gap of 0.5 s the next lane in turn
   after the last one gets the grant, if it has a carton waiting and is not jammed, and the
   outfeed is ready. A lane's release runs only while the outfeed is ready and the lane is not
   jammed. Each lane counts its cartons, and each jam counts once. *)
FUNCTION_BLOCK ClassicMerge
VAR_INPUT
    Lane1Waiting : BOOL;
    Lane2Waiting : BOOL;
    Lane3Waiting : BOOL;
    Lane1Jam : BOOL;
    Lane2Jam : BOOL;
    Lane3Jam : BOOL;
    DownstreamReady : BOOL;
    ExitEye : BOOL;
END_VAR
VAR_OUTPUT
    Lane1Release : BOOL;
    Lane2Release : BOOL;
    Lane3Release : BOOL;
    GrantedLane : INT;
    Lane1Cartons : UDINT;
    Lane2Cartons : UDINT;
    Lane3Cartons : UDINT;
    JamCount : INT;
END_VAR
VAR
    LastLane : INT;
    Offset : INT;
    Candidate : INT;
    Gap : TON;
    CartonPassed : F_TRIG;
    Jam1Edge : R_TRIG;
    Jam2Edge : R_TRIG;
    Jam3Edge : R_TRIG;
END_VAR

CartonPassed(CLK := ExitEye);
IF GrantedLane <> INT#0 AND CartonPassed.Q THEN
    GrantedLane := INT#0;
END_IF;
Gap(IN := GrantedLane = INT#0, PT := T#500ms);
IF GrantedLane = INT#0 AND Gap.Q AND DownstreamReady THEN
    FOR Offset := INT#1 TO INT#3 DO
        Candidate := (LastLane + Offset - INT#1) MOD INT#3 + INT#1;
        IF GrantedLane = INT#0 AND LaneReady(Candidate, Lane1Waiting, Lane2Waiting, Lane3Waiting, Lane1Jam, Lane2Jam, Lane3Jam) THEN
            GrantedLane := Candidate;
        END_IF;
    END_FOR;
    CASE GrantedLane OF
        1: Lane1Cartons := Lane1Cartons + UDINT#1;
        2: Lane2Cartons := Lane2Cartons + UDINT#1;
        3: Lane3Cartons := Lane3Cartons + UDINT#1;
    END_CASE;
    IF GrantedLane <> INT#0 THEN
        LastLane := GrantedLane;
    END_IF;
END_IF;
Lane1Release := GrantedLane = INT#1 AND DownstreamReady AND NOT Lane1Jam;
Lane2Release := GrantedLane = INT#2 AND DownstreamReady AND NOT Lane2Jam;
Lane3Release := GrantedLane = INT#3 AND DownstreamReady AND NOT Lane3Jam;
Jam1Edge(CLK := Lane1Jam);
Jam2Edge(CLK := Lane2Jam);
Jam3Edge(CLK := Lane3Jam);
JamCount := JamCount + BOOL_TO_INT(Jam1Edge.Q) + BOOL_TO_INT(Jam2Edge.Q) + BOOL_TO_INT(Jam3Edge.Q);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Merge : ClassicMerge;
    Lane1Waiting : BOOL;
    Lane2Waiting : BOOL;
    Lane3Waiting : BOOL;
    Lane1Jam : BOOL;
    Lane2Jam : BOOL;
    Lane3Jam : BOOL;
    DownstreamReady : BOOL;
    ExitEye : BOOL;
END_VAR

Merge(Lane1Waiting := Lane1Waiting, Lane2Waiting := Lane2Waiting, Lane3Waiting := Lane3Waiting, Lane1Jam := Lane1Jam,
      Lane2Jam := Lane2Jam, Lane3Jam := Lane3Jam, DownstreamReady := DownstreamReady, ExitEye := ExitEye);
END_PROGRAM
