(* The weighing station asks its scale for the weight about once a second over TCP, written as a
   CODESYS program writes it with the SysSocket library: a socket that is made non-blocking, and
   one call a scan that either answers or says ERR_SOCK_WOULDBLOCK, "not yet". The scale answers
   each request, the letter W and the line's end CR LF, with its reading and the line's end, such
   as +0012.345 kg CR LF. *)
PROGRAM WeighingStation
VAR
    Step : INT;
    Socket : RTS_IEC_HANDLE;
    ScaleAddress : SOCKADDRESS;
    NonBlocking : DINT := 1;
    Result : RTS_IEC_RESULT;
    (* Why the connection failed or ended, in CODESYS's result codes, and ERR_OK while it stands. *)
    Failure : RTS_IEC_RESULT;
    Request : ARRAY[0..2] OF BYTE := [16#57, 16#0D, 16#0A];
    Reply : ARRAY[0..31] OF BYTE;
    Received : __XINT;
    Reader : LineReader;
    Weight : STRING[40];
    Replies : UDINT;
    AskTimer : TON;
    RetryTimer : TON;
END_VAR
    CASE Step OF
        0: (* A stream socket, made non-blocking, so that no call waits for the network. *)
            Socket := SysSockCreate(SOCKET_AF_INET, SOCKET_STREAM, SOCKET_IPPROTO_TCP, ADR(Result));
            IF Socket <> RTS_INVALID_HANDLE THEN
                SysSockIoctl(Socket, SOCKET_FIONBIO, ADR(NonBlocking));
                ScaleAddress.sin_family := SOCKET_AF_INET;
                ScaleAddress.sin_port := SysSockHtons(4001);
                ScaleAddress.sin_addr.ulAddr := SysSockHtonl(SOCKET_INADDR_LOOPBACK);
                Step := 1;
            END_IF;
        1: (* The first call starts the connection, and each call after it asks how it went. *)
            Result := SysSockConnect(Socket, ADR(ScaleAddress), SIZEOF(ScaleAddress));
            IF Result = Errors.ERR_OK THEN
                Failure := Errors.ERR_OK;
                Step := 2;
            ELSIF Result <> Errors.ERR_SOCK_WOULDBLOCK THEN
                Failure := Result;
                Step := 3;
            END_IF;
        2: (* Connected: a request about once a second, and the bytes of the replies as they come. *)
            AskTimer(IN := NOT AskTimer.Q, PT := T#1s);
            IF AskTimer.Q THEN
                SysSockSend(Socket, ADR(Request), SIZEOF(Request), SOCKET_MSG_NONE, ADR(Result));
            END_IF;
            Received := SysSockRecv(Socket, ADR(Reply), SIZEOF(Reply), SOCKET_MSG_NONE, ADR(Result));
            (* An input that a call leaves out keeps its last value, so Clear is taken back here. *)
            Reader(Bytes := Reply, Count := __XINT_TO_DINT(Received), Clear := FALSE);
            IF Reader.Lines <> Replies THEN
                Replies := Reader.Lines;
                Weight := Reader.Line;
            END_IF;
            IF Result <> Errors.ERR_OK AND Result <> Errors.ERR_SOCK_WOULDBLOCK THEN
                Failure := Result;
                Step := 3;
            END_IF;
        3: (* The connection failed or ended, and Failure says why. Without the scale there is no
              weight, and the socket goes. *)
            SysSockClose(Socket);
            Socket := RTS_INVALID_HANDLE;
            Reader(Bytes := Reply, Count := 0, Clear := TRUE);
            Weight := '';
            Step := 4;
        4: (* The next attempt comes 2 s later. *)
            RetryTimer(IN := TRUE, PT := T#2s);
            IF RetryTimer.Q THEN
                RetryTimer(IN := FALSE);
                Step := 0;
            END_IF;
    ELSE
        Step := 0;
    END_CASE;
END_PROGRAM
