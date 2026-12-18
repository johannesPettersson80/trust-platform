(* A simulated scale, so that the example runs on one computer. It is the server's side of the same
   calls: it listens on 127.0.0.1, port 4001, serves one client, and answers each request line with
   its reading, such as +0012.345 kg CR LF. Off (%IX0.0) switches it off, and Grams (%IW2) is the
   load on it. *)
PROGRAM ScaleDevice
VAR
    Off : BOOL;
    Grams : INT;
    Step : INT;
    Listener : RTS_IEC_HANDLE;
    Client : RTS_IEC_HANDLE;
    ScaleAddress : SOCKADDRESS;
    ClientAddress : SOCKADDRESS;
    ClientAddressSize : DINT;
    NonBlocking : DINT := 1;
    Result : RTS_IEC_RESULT;
    Requests : LineReader;
    Rx : ARRAY[0..15] OF BYTE;
    Received : __XINT;
    Answered : UDINT;
    Text : STRING[40];
END_VAR
    (* Switched off, the scale closes its connection and its port. *)
    IF Off AND Step <> 0 THEN
        SysSockClose(Client);
        SysSockClose(Listener);
        Client := RTS_INVALID_HANDLE;
        Listener := RTS_INVALID_HANDLE;
        Step := 0;
    END_IF;

    CASE Step OF
        0: (* Switched on: a listening socket on the scale's port. *)
            IF NOT Off THEN
                Listener := SysSockCreate(SOCKET_AF_INET, SOCKET_STREAM, SOCKET_IPPROTO_TCP, ADR(Result));
                SysSockIoctl(Listener, SOCKET_FIONBIO, ADR(NonBlocking));
                ScaleAddress.sin_family := SOCKET_AF_INET;
                ScaleAddress.sin_port := SysSockHtons(4001);
                ScaleAddress.sin_addr.ulAddr := SysSockHtonl(SOCKET_INADDR_LOOPBACK);
                SysSockBind(Listener, ADR(ScaleAddress), SIZEOF(ScaleAddress));
                SysSockListen(Listener, 1);
                Step := 1;
            END_IF;
        1: (* The scale serves one client at a time: the station. *)
            ClientAddressSize := SIZEOF(ClientAddress);
            Client := SysSockAccept(Listener, ADR(ClientAddress), ADR(ClientAddressSize), ADR(Result));
            IF Client <> RTS_INVALID_HANDLE THEN
                Step := 2;
            END_IF;
        2: (* Each line is a request, which the scale answers with its reading. *)
            Received := SysSockRecv(Client, ADR(Rx), SIZEOF(Rx), SOCKET_MSG_NONE, ADR(Result));
            Requests(Bytes := Rx, Count := __XINT_TO_DINT(Received));
            IF Requests.Lines <> Answered THEN
                Answered := Requests.Lines;
                Text := Reading(Grams);
                SysSockSend(Client, ADR(Text), LEN(Text), SOCKET_MSG_NONE, ADR(Result));
            ELSIF Result <> Errors.ERR_OK AND Result <> Errors.ERR_SOCK_WOULDBLOCK THEN
                (* The station left: the scale waits for the next client. *)
                SysSockClose(Client);
                Client := RTS_INVALID_HANDLE;
                Step := 1;
            END_IF;
    ELSE
        Step := 0;
    END_CASE;
END_PROGRAM
