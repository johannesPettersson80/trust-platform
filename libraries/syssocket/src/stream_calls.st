(* The SysSock calls of a stream socket (specification 49 §14 items 4, 7 and 8): create, close, bind,
   connect, listen, accept, send and receive. Each call takes what the runtime wrote into the socket's
   block, answers at once, and calls the block, so that the runtime writes it again before the next
   scan. *)
NAMESPACE SysSocket

(* A new socket: a stream of TCP or a datagram socket of UDP, blocking until SysSockIoctl says
   otherwise. *)
FUNCTION SysSockCreate : RTS_IEC_HANDLE
VAR_INPUT
    iAddressFamily : INT;
    diType : DINT;
    diProtocol : DINT;
    pResult : POINTER TO RTS_IEC_RESULT;
END_VAR
VAR
    n : INT;
    kind : SlotKind;
END_VAR
    SysSockCreate := RTS_INVALID_HANDLE;
    IF iAddressFamily <> SOCKET_AF_INET THEN
        Answer(pResult, Errors.ERR_SOCK_AFUNSUPPORTED);
        RETURN;
    END_IF;
    IF diType = SOCKET_STREAM AND (diProtocol = 0 OR diProtocol = SOCKET_IPPROTO_TCP) THEN
        kind := SlotKind#Stream;
    ELSIF diType = SOCKET_DGRAM AND (diProtocol = 0 OR diProtocol = SOCKET_IPPROTO_UDP) THEN
        kind := SlotKind#Datagram;
    ELSE
        Answer(pResult, Errors.ERR_SOCK_PROTOUNSUPPORTED);
        RETURN;
    END_IF;
    n := FindFree();
    IF n = 0 THEN
        Answer(pResult, Errors.ERR_SOCK_NOBUFFER);
        RETURN;
    END_IF;
    Info[n] := Fresh;
    Info[n].Kind := kind;
    Info[n].Seen := Writes(n);
    Answer(pResult, Errors.ERR_OK);
    SysSockCreate := HandleOf(n);
END_FUNCTION

(* Closes a socket: the runtime closes its connection or its socket between the scans, and the slot is
   free again once the block has been written. A listener closes the slots that wait for clients,
   too. *)
FUNCTION SysSockClose : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
END_VAR
VAR
    n : INT;
    w : INT;
END_VAR
    n := Lookup(hSocket);
    IF n = 0 THEN
        SysSockClose := Errors.ERR_SOCK_NOTSOCKET;
        RETURN;
    END_IF;
    IF Info[n].Kind = SlotKind#Listener THEN
        FOR w := 1 TO SlotCount DO
            IF Info[w].Kind = SlotKind#Waiting AND Info[w].Owner = n AND NOT Info[w].Closing THEN
                Release(w);
            END_IF;
        END_FOR;
    END_IF;
    Release(n);
    SysSockClose := Errors.ERR_OK;
END_FUNCTION

(* Gives a socket its local address: a datagram socket opens on it, and a stream socket keeps it for
   SysSockListen. A socket that has its address already, from a bind, a connect or an accept,
   answers ERR_PARAMETER, as an operating system's bind() refuses it, and stays as it was. *)
FUNCTION SysSockBind : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    pSockAddr : POINTER TO SOCKADDRESS;
    diSockAddrSize : DINT;
END_VAR
VAR
    n : INT;
END_VAR
    n := Lookup(hSocket);
    IF n = 0 THEN
        SysSockBind := Errors.ERR_SOCK_NOTSOCKET;
        RETURN;
    END_IF;
    IF pSockAddr = 0 OR diSockAddrSize < AddressSize THEN
        SysSockBind := Errors.ERR_PARAMETER;
        RETURN;
    END_IF;
    IF pSockAddr^.sin_family <> SOCKET_AF_INET THEN
        SysSockBind := Errors.ERR_SOCK_AFUNSUPPORTED;
        RETURN;
    END_IF;
    IF (Info[n].Kind <> SlotKind#Stream AND Info[n].Kind <> SlotKind#Datagram) OR Info[n].Server OR Info[n].Bound
       OR Info[n].Connecting THEN
        SysSockBind := Errors.ERR_PARAMETER;
        RETURN;
    END_IF;
    Info[n].BindHost := AddrText(pSockAddr^.sin_addr);
    Info[n].BindPort := HostPort(pSockAddr^.sin_port);
    Info[n].Bound := TRUE;
    IF Info[n].Kind = SlotKind#Datagram THEN
        Info[n].Enabled := TRUE;
        Drive(n, FALSE, 0);
    END_IF;
    SysSockBind := Errors.ERR_OK;
END_FUNCTION

(* Connects a stream socket to an address, one call after the other until it answers: the first call
   starts the connection and answers ERR_SOCK_WOULDBLOCK, and each later one answers by what the
   runtime has done, ERR_SOCK_WOULDBLOCK while it connects, ERR_OK once it is connected, or why it
   failed. An address that SysSockGetHostByName gave for a name connects to the name. *)
FUNCTION SysSockConnect : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    pSockAddr : POINTER TO SOCKADDRESS;
    diSockAddrSize : DINT;
END_VAR
VAR
    n : INT;
    host : STRING[80];
    port : UINT;
END_VAR
    n := Lookup(hSocket);
    IF n = 0 THEN
        SysSockConnect := Errors.ERR_SOCK_NOTSOCKET;
        RETURN;
    END_IF;
    IF Info[n].Kind <> SlotKind#Stream OR Info[n].Server THEN
        SysSockConnect := Errors.ERR_NOT_SUPPORTED;
        RETURN;
    END_IF;
    IF pSockAddr = 0 OR diSockAddrSize < AddressSize THEN
        SysSockConnect := Errors.ERR_PARAMETER;
        RETURN;
    END_IF;
    IF pSockAddr^.sin_family <> SOCKET_AF_INET THEN
        SysSockConnect := Errors.ERR_SOCK_AFUNSUPPORTED;
        RETURN;
    END_IF;
    IF NOT Info[n].NonBlocking THEN
        Refuse(n, 'SysSockConnect');
        SysSockConnect := Errors.ERR_NOT_SUPPORTED;
        RETURN;
    END_IF;
    IF Info[n].Bound AND Info[n].BindPort <> 0 THEN
        SysSockConnect := Errors.ERR_NOT_SUPPORTED;
        RETURN;
    END_IF;
    port := HostPort(pSockAddr^.sin_port);
    IF NOT Info[n].Connecting THEN
        IF NOT HostText(pSockAddr^.sin_addr, host) THEN
            SysSockConnect := Errors.ERR_SOCK_HOSTNOTFOUND;
            RETURN;
        END_IF;
        Info[n].PeerHost := host;
        Info[n].PeerAddr := pSockAddr^.sin_addr;
        Info[n].PeerPort := port;
        Info[n].Connecting := TRUE;
        Info[n].Enabled := TRUE;
        Drive(n, FALSE, 0);
        SysSockConnect := Errors.ERR_SOCK_WOULDBLOCK;
        RETURN;
    END_IF;
    IF pSockAddr^.sin_addr.ulAddr <> Info[n].PeerAddr.ulAddr OR port <> Info[n].PeerPort THEN
        SysSockConnect := Errors.ERR_SOCK_ISCONNECTED;
        RETURN;
    END_IF;
    Intake(n);
    IF Info[n].Failed THEN
        Info[n].PendingError := 0;
        SysSockConnect := Info[n].FailCode;
    ELSIF Info[n].Gone THEN
        SysSockConnect := Info[n].EndCode;
    ELSIF Info[n].Connected THEN
        SysSockConnect := Errors.ERR_OK;
    ELSE
        SysSockConnect := Errors.ERR_SOCK_WOULDBLOCK;
    END_IF;
    Drive(n, FALSE, 0);
END_FUNCTION

(* Turns a bound stream socket into a listener, which keeps up to the backlog of slots, at most
   MaxWaiting, waiting for clients on its address and port. A socket that connects or is connected
   cannot listen: it answers ERR_SOCK_ISCONNECTED, as an operating system's listen() does, and stays
   as it is (§14 item 4). *)
FUNCTION SysSockListen : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    diMaxConnections : DINT;
END_VAR
VAR
    n : INT;
END_VAR
    n := Lookup(hSocket);
    IF n = 0 THEN
        SysSockListen := Errors.ERR_SOCK_NOTSOCKET;
        RETURN;
    END_IF;
    (* A client that SysSockConnect started, whatever has come of it since, and a client that
       SysSockAccept took, which is the one stream socket whose block is a server's. *)
    IF Info[n].Kind = SlotKind#Stream AND (Info[n].Connecting OR Info[n].Server) THEN
        SysSockListen := Errors.ERR_SOCK_ISCONNECTED;
        RETURN;
    END_IF;
    IF Info[n].Kind <> SlotKind#Stream OR NOT Info[n].Bound OR Info[n].BindPort = 0 OR diMaxConnections < 1 THEN
        SysSockListen := Errors.ERR_PARAMETER;
        RETURN;
    END_IF;
    IF diMaxConnections > INT_TO_DINT(MaxWaiting) THEN
        Info[n].Backlog := MaxWaiting;
    ELSE
        Info[n].Backlog := DINT_TO_INT(diMaxConnections);
    END_IF;
    Info[n].Kind := SlotKind#Listener;
    IF Arm(n) = 0 THEN
        Info[n].Kind := SlotKind#Stream;
        SysSockListen := Errors.ERR_SOCK_NOBUFFER;
        RETURN;
    END_IF;
    SysSockListen := Errors.ERR_OK;
END_FUNCTION

(* Takes a client of a listener: the handle of the slot whose server a client has connected to, or
   RTS_INVALID_HANDLE with ERR_SOCK_WOULDBLOCK while none has. *)
FUNCTION SysSockAccept : RTS_IEC_HANDLE
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    pSockAddr : POINTER TO SOCKADDRESS;
    pdiSockAddrSize : POINTER TO DINT;
    pResult : POINTER TO RTS_IEC_RESULT;
END_VAR
VAR
    n : INT;
    w : INT;
    code : UDINT;
END_VAR
    SysSockAccept := RTS_INVALID_HANDLE;
    n := Lookup(hSocket);
    IF n = 0 THEN
        Answer(pResult, Errors.ERR_SOCK_NOTSOCKET);
        RETURN;
    END_IF;
    IF Info[n].Kind <> SlotKind#Listener THEN
        Answer(pResult, Errors.ERR_PARAMETER);
        RETURN;
    END_IF;
    IF NOT Info[n].NonBlocking THEN
        Refuse(n, 'SysSockAccept');
        Answer(pResult, Errors.ERR_NOT_SUPPORTED);
        RETURN;
    END_IF;
    code := Errors.ERR_SOCK_WOULDBLOCK;
    FOR w := 1 TO SlotCount DO
        IF Info[w].Kind = SlotKind#Waiting AND Info[w].Owner = n AND NOT Info[w].Closing THEN
            Intake(w);
            IF Info[w].Connected OR Info[w].WasConnected THEN
                (* The client is there, or came and left before it was taken: its bytes are held,
                   and a read answers the end after them (§14 item 8). *)
                Info[w].Kind := SlotKind#Stream;
                Info[w].Owner := 0;
                Info[w].NonBlocking := Info[n].NonBlocking;
                Info[w].WasConnected := TRUE;
                FillAddress(Info[w].ClientHost, Info[w].ClientPort, pSockAddr, pdiSockAddrSize);
                Drive(w, FALSE, 0);
                Arm(n);
                Answer(pResult, Errors.ERR_OK);
                SysSockAccept := HandleOf(w);
                RETURN;
            ELSE
                IF Info[w].Failing THEN
                    code := Info[w].Result;
                END_IF;
                Drive(w, FALSE, 0);
            END_IF;
        END_IF;
    END_FOR;
    IF Arm(n) = 0 THEN
        code := Errors.ERR_SOCK_NOBUFFER;
    END_IF;
    Answer(pResult, code);
END_FUNCTION

(* Sends bytes of a connected stream socket: as many as Tx has room for behind those of this scan's
   earlier sends, which the call answers. The runtime sends what a scan gathered as one, behind what
   the scans before sent. *)
FUNCTION SysSockSend : __XINT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    pbyBuffer : POINTER TO BYTE;
    diBufferSize : __XINT;
    diFlags : DINT;
    pResult : POINTER TO RTS_IEC_RESULT;
END_VAR
VAR
    n : INT;
    size : DINT;
    i : DINT;
    code : UDINT;
END_VAR
    SysSockSend := 0;
    n := Prepare(hSocket, pbyBuffer, diBufferSize, diFlags, pResult, 'SysSockSend', SlotKind#Stream);
    IF n = 0 THEN
        RETURN;
    END_IF;
    Intake(n);
    IF Info[n].SendFailed THEN
        (* The failure of an earlier send is answered once (§14 item 11, D6). *)
        code := Info[n].SendFailCode;
        Info[n].SendFailed := FALSE;
        Info[n].PendingError := 0;
    ELSIF Info[n].Gone THEN
        code := Info[n].EndCode;
    ELSIF Info[n].Failed THEN
        code := Info[n].FailCode;
    ELSIF NOT Info[n].Connected THEN
        code := Errors.ERR_SOCK_NOTCONNECTED;
    ELSIF NOT SendRoom(n) THEN
        code := Errors.ERR_SOCK_WOULDBLOCK;
    ELSE
        code := Errors.ERR_OK;
    END_IF;
    IF code <> Errors.ERR_OK THEN
        Drive(n, FALSE, 0);
        Answer(pResult, code);
        RETURN;
    END_IF;
    size := BatchSize - Info[n].Placed;
    IF diBufferSize < DINT_TO___XINT(size) THEN
        size := __XINT_TO_DINT(diBufferSize);
    END_IF;
    FOR i := 0 TO size - 1 DO
        Tx[n][Info[n].Placed + i] := pbyBuffer[i];
    END_FOR;
    Info[n].Placed := Info[n].Placed + size;
    Drive(n, TRUE, DINT_TO_UDINT(Info[n].Placed));
    Answer(pResult, Errors.ERR_OK);
    SysSockSend := DINT_TO___XINT(size);
END_FUNCTION

(* Takes bytes of a stream socket, in the order they arrived: up to what the buffer holds of those the
   runtime has written, which the call answers. At the end of the connection it answers 0 and why. *)
FUNCTION SysSockRecv : __XINT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    pbyBuffer : POINTER TO BYTE;
    diBufferSize : __XINT;
    diFlags : DINT;
    pResult : POINTER TO RTS_IEC_RESULT;
END_VAR
VAR
    n : INT;
    size : DINT;
    held : DINT;
    i : DINT;
    code : UDINT;
END_VAR
    SysSockRecv := 0;
    n := Prepare(hSocket, pbyBuffer, diBufferSize, diFlags, pResult, 'SysSockRecv', SlotKind#Stream);
    IF n = 0 THEN
        RETURN;
    END_IF;
    Intake(n);
    IF Info[n].SendFailed THEN
        code := Info[n].SendFailCode;
        Info[n].SendFailed := FALSE;
        Info[n].PendingError := 0;
        Drive(n, FALSE, 0);
        Answer(pResult, code);
        RETURN;
    END_IF;
    held := Info[n].HoldLen - Info[n].HoldPos;
    IF held > 0 THEN
        IF diBufferSize < DINT_TO___XINT(held) THEN
            size := __XINT_TO_DINT(diBufferSize);
        ELSE
            size := held;
        END_IF;
        FOR i := 0 TO size - 1 DO
            pbyBuffer[i] := Hold[n][Info[n].HoldPos + i];
        END_FOR;
        Info[n].HoldPos := Info[n].HoldPos + size;
        IF Info[n].HoldPos = Info[n].HoldLen THEN
            Info[n].HoldPos := 0;
            Info[n].HoldLen := 0;
        END_IF;
        Drive(n, FALSE, 0);
        Answer(pResult, Errors.ERR_OK);
        SysSockRecv := DINT_TO___XINT(size);
        RETURN;
    END_IF;
    IF Info[n].Ended THEN
        code := Info[n].EndCode;
    ELSIF Info[n].Failed THEN
        code := Info[n].FailCode;
    ELSIF Info[n].Connected OR Info[n].Gone THEN
        (* After the end, bytes that arrived before it may still come. *)
        code := Errors.ERR_SOCK_WOULDBLOCK;
    ELSE
        code := Errors.ERR_SOCK_NOTCONNECTED;
    END_IF;
    Drive(n, FALSE, 0);
    Answer(pResult, code);
END_FUNCTION

END_NAMESPACE
