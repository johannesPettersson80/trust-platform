USING Comm;

(* The globals that the points of enip.toml bind: the runtime puts each point's value into its
   global, and its quality into the global of the same name with _quality. *)
VAR_GLOBAL
    line1_speed : DINT;
    line1_speed_quality : PointQuality;
    line1_setpoint : DINT;
END_VAR

(* A line station: it shows the speed that its controller measures and says whether it is current,
   asks the controller for its batch count once a second with a message, and gives the controller
   the speed to run at, which the operator sets with Request (%IW0). *)
PROGRAM LineStation
VAR_EXTERNAL
    line1_speed : DINT;
    line1_speed_quality : PointQuality;
    line1_setpoint : DINT;
END_VAR
VAR
    Request : INT;
    Speed : DINT;
    Current : BOOL;
    Ask : EnipMessage;
    AskTimer : TON;
    Reply : ARRAY[0..3] OF BYTE;
    Raw : DWORD;
    Batches : DINT;
    Replies : UDINT;
END_VAR
    (* The speed is shown only while the point is Good: a controller that is gone leaves the last
       value in the global, and nobody should go on with it. *)
    Current := line1_speed_quality = PointQuality#Good;
    IF Current THEN
        Speed := line1_speed;
    ELSE
        Speed := 0;
    END_IF;

    line1_setpoint := INT_TO_DINT(Request);

    AskTimer(IN := NOT AskTimer.Q, PT := T#1s);
    Ask(Execute := AskTimer.Q, Host := '127.0.0.1', Port := 44818, Slot := 0,
        Tag := 'Batch_Count', Elements := 1, Data := Reply);
    IF Ask.Done THEN
        Raw := SHL(BYTE_TO_DWORD(Reply[3]), INT#24) OR SHL(BYTE_TO_DWORD(Reply[2]), INT#16)
            OR SHL(BYTE_TO_DWORD(Reply[1]), INT#8) OR BYTE_TO_DWORD(Reply[0]);
        Batches := DWORD_TO_DINT(Raw);
        Replies := Replies + UDINT#1;
    END_IF;
END_PROGRAM
