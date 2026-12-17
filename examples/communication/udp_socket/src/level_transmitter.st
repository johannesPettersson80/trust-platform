USING Comm;

(* A simulated level transmitter, so that the example runs on one computer. It receives on
   127.0.0.1, port 4002, and answers each request datagram, a datagram that starts with the letter
   L, to the address and port the request came from, with one datagram: the level in millimetres as
   decimal digits, such as 1250. Off (%IX0.0) switches it off, and Millimetres (%IW2) is the level. *)
PROGRAM LevelTransmitter
VAR
    Off : BOOL;
    Millimetres : INT;
    Socket : UdpSocket;
    Rx : ARRAY[0..15] OF BYTE;
    Tx : ARRAY[0..15] OF BYTE;
    TxLength : UDINT;
    SendReading : BOOL;
    Requester : STRING[80];
    RequesterPort : UINT;
    Text : STRING[16];
    Requests : UDINT;
    k : INT;
END_VAR
    Socket(Enable := NOT Off, LocalHost := '127.0.0.1', LocalPort := 4002,
           RemoteHost := Requester, RemotePort := RequesterPort, TxLength := TxLength,
           Send := SendReading, RxBuffer := Rx, TxBuffer := Tx);
    SendReading := FALSE;

    (* The answer goes to where the request came from, which the block says in FromHost and
       FromPort until its next write. The bytes of the answer are in Tx before the next call, which
       sends them with a rising edge of Send. *)
    IF Socket.Received > 0 AND Rx[0] = 16#4C THEN
        Requests := Requests + 1;
        Requester := Socket.FromHost;
        RequesterPort := Socket.FromPort;
        Text := INT_TO_STRING(Millimetres);
        TxLength := INT_TO_UDINT(LEN(Text));
        FOR k := 1 TO LEN(Text) DO
            Tx[k - 1] := CHAR_TO_BYTE(STRING_TO_CHAR(MID(Text, 1, k)));
        END_FOR;
        SendReading := TRUE;
    END_IF;
END_PROGRAM
