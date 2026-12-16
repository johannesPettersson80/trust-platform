USING Comm;

(* The tank's monitor asks its level transmitter for the level once a second, over UDP. A request
   is a datagram that holds the letter L. The transmitter answers it with a datagram that holds
   the level in millimetres as decimal digits, such as 1250. *)
PROGRAM TankMonitor
VAR
    Asker : UdpSocket;
    AskerLink : Link;
    AskTimer : TON;
    Silence : TON;
    Request : ARRAY[0..0] OF BYTE := [16#4C];
    Reply : ARRAY[0..15] OF BYTE;
    LevelMm : UDINT;
    LevelKnown : BOOL;
    Replies : UDINT;
    AnsweredBy : STRING[40];
    Heard : BOOL;
    Digits : UDINT;
    i : UDINT;
END_VAR
    (* A pulse about once a second while the socket is open: each one sends the request. *)
    AskTimer(IN := Asker.Ready AND NOT AskTimer.Q, PT := T#1s);
    Asker(Enable := TRUE, LocalHost := '127.0.0.1', LocalPort := 4001,
          RemoteHost := '127.0.0.1', RemotePort := 4002, TxLength := 1, Send := AskTimer.Q,
          RxBuffer := Reply, TxBuffer := Request);

    (* A datagram is a whole message: one write of the block gives one reply, never a part of
       one, and no line's end is needed to find where it stops. *)
    Heard := Asker.Received > 0;
    IF Heard THEN
        Digits := 0;
        FOR i := 0 TO Asker.Received - 1 DO
            IF Reply[i] >= 16#30 AND Reply[i] <= 16#39 THEN
                Digits := Digits * 10 + (BYTE_TO_UDINT(Reply[i]) - 16#30);
            END_IF;
        END_FOR;
        LevelMm := Digits;
        Replies := Replies + 1;
        AnsweredBy := CONCAT(Asker.FromHost, ':', UINT_TO_STRING(Asker.FromPort));
    END_IF;

    (* UDP tells the sender nothing when a datagram is lost or the transmitter is off: only the
       protocol does, as a reply that does not come. So the monitor says the level is unknown
       after 3 s without a reply. *)
    Silence(IN := Asker.Ready AND NOT Heard, PT := T#3s);
    LevelKnown := Replies > 0 AND NOT Silence.Q;

    (* The socket's link: its state and its latest error. It says that the socket is open, not that
       the transmitter answers. *)
    AskerLink(Name := 'udp:Tank.Asker', AlarmDelay := T#10s);
END_PROGRAM
