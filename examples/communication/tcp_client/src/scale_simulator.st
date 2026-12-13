USING Comm;

(* A simulated scale, so that the example runs on one computer. It listens on 127.0.0.1, port
   4001, and answers each request line with its reading, such as +0012.345 kg CR LF. It sends the
   number first and the rest 0.3 s later, as a scale behind a serial-to-Ethernet converter may.
   Off (%IX0.0) switches it off, and Grams (%IW2) is the load on it. *)
PROGRAM ScaleSimulator
VAR
    Off : BOOL;
    Grams : INT;
    Server : TcpServer;
    Rx : ARRAY[0..15] OF BYTE;
    Tx : ARRAY[0..15] OF BYTE;
    TxLength : UDINT;
    SendText : BOOL;
    Text : STRING[16];
    Requests : UDINT;
    Step : INT;
    Pause : TON;
    Load : DINT;
    i : UDINT;
    k : INT;
END_VAR
    Server(Enable := NOT Off, LocalHost := '127.0.0.1', Port := 4001, TxLength := TxLength,
           Send := SendText, RxBuffer := Rx, TxBuffer := Tx);
    SendText := FALSE;

    (* Each LF ends a request. *)
    IF Server.Received > 0 THEN
        FOR i := 0 TO Server.Received - 1 DO
            IF Rx[i] = 16#0A THEN
                Requests := Requests + 1;
            END_IF;
        END_FOR;
    END_IF;
    IF NOT Server.Connected THEN
        Requests := 0;
        Step := 0;
    END_IF;

    CASE Step OF
        0: (* The number: the sign, the kilograms in four digits and the grams in three. *)
            IF Requests > 0 THEN
                Requests := Requests - 1;
                Load := ABS(INT_TO_DINT(Grams));
                IF Grams < 0 THEN
                    Text := '-';
                ELSE
                    Text := '+';
                END_IF;
                Text := CONCAT(Text, RIGHT(CONCAT('000', DINT_TO_STRING(Load / 1000)), 4), '.',
                               RIGHT(CONCAT('00', DINT_TO_STRING(Load MOD 1000)), 3));
                SendText := TRUE;
                Step := 1;
            END_IF;
        1: (* The block reads Tx until the send is done, so Tx keeps its bytes until then. *)
            IF Server.Done THEN
                Step := 2;
            END_IF;
        2: (* 0.3 s later, the unit and the line's end. *)
            Pause(IN := TRUE, PT := T#300ms);
            IF Pause.Q THEN
                Pause(IN := FALSE);
                Text := ' kg$R$L';
                SendText := TRUE;
                Step := 3;
            END_IF;
        3:
            IF Server.Done THEN
                Step := 0;
            END_IF;
    END_CASE;

    (* A text to send: its characters into Tx, sent by the rising edge of Send at the next call. *)
    IF SendText THEN
        TxLength := INT_TO_UDINT(LEN(Text));
        FOR k := 1 TO LEN(Text) DO
            Tx[k - 1] := CHAR_TO_BYTE(STRING_TO_CHAR(MID(Text, 1, k)));
        END_FOR;
    END_IF;
END_PROGRAM
