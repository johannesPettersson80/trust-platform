USING Comm;

(* The weighing station asks its scale for the weight about once a second, over TCP. The scale
   answers each request, the letter W and the line's end CR LF, with its reading and the line's
   end, such as +0012.345 kg CR LF. *)
PROGRAM WeighingStation
VAR
    Scale : TcpClient;
    ScaleLink : Link;
    AskTimer : TON;
    Request : ARRAY[0..2] OF BYTE := [16#57, 16#0D, 16#0A];
    Reply : ARRAY[0..31] OF BYTE;
    Line : STRING[40];
    Weight : STRING[40];
    Replies : UDINT;
    i : UDINT;
END_VAR
    (* A pulse about once a second while the scale is connected: each one sends the request. *)
    AskTimer(IN := Scale.Connected AND NOT AskTimer.Q, PT := T#1s);
    Scale(Enable := TRUE, Host := '127.0.0.1', Port := 4001, RetryTime := T#2s,
          TxLength := 3, Send := AskTimer.Q, RxBuffer := Reply, TxBuffer := Request);

    (* TCP carries a stream of bytes, not messages: a reply may come in several parts, or two
       replies in one. So the station collects the bytes until LF ends a reply, and drops CR. *)
    IF Scale.Received > 0 THEN
        FOR i := 0 TO Scale.Received - 1 DO
            IF Reply[i] = 16#0A THEN
                Weight := Line;
                Replies := Replies + 1;
                Line := '';
            ELSIF Reply[i] <> 16#0D THEN
                Line := CONCAT(Line, CHAR_TO_STRING(BYTE_TO_CHAR(Reply[i])));
            END_IF;
        END_FOR;
    END_IF;

    (* Without the scale there is no weight: the part of a reply that came is dropped, and so is
       the last weight, so that nobody goes on with a weight the scale no longer gives. *)
    IF NOT Scale.Connected THEN
        Line := '';
        Weight := '';
    END_IF;

    (* The scale's link: its state, its latest error, and an alarm after 10 s without the scale. *)
    ScaleLink(Name := 'tcp:Station.Scale', AlarmDelay := T#10s);
END_PROGRAM
