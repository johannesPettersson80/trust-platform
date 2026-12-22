(* The SysSock calls of a datagram socket (specification 49 §14 items 4 and 7): SysSockSendTo and
   SysSockRecvFrom. A datagram socket is a Comm.UdpSocket: SysSockBind opens it, and the first call
   that sends or receives opens one that was not bound, on a port the network chooses (§6 item 1). A
   send goes through the block's send, so that the runtime checks its destination with the rule
   of §3 item 1 and §6 item 3, the one rule that every UDP send has. *)
NAMESPACE SysSocket

(* Sends one datagram of up to BatchSize bytes to an address, one in a scan. An address that
   SysSockGetHostByName gave for a name sends to the name. *)
FUNCTION SysSockSendTo : __XINT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    pbyBuffer : POINTER TO BYTE;
    diBufferSize : __XINT;
    diFlags : DINT;
    pSockAddr : POINTER TO SOCKADDRESS;
    diSockAddrSize : DINT;
    pResult : POINTER TO RTS_IEC_RESULT;
END_VAR
VAR
    n : INT;
    size : DINT;
    i : DINT;
    code : UDINT;
    host : STRING[80];
END_VAR
    SysSockSendTo := 0;
    n := Prepare(hSocket, pbyBuffer, diBufferSize, diFlags, pResult, 'SysSockSendTo', SlotKind#Datagram);
    IF n = 0 THEN
        RETURN;
    END_IF;
    IF diBufferSize > DINT_TO___XINT(BatchSize) THEN
        Answer(pResult, Errors.ERR_SOCK_MSGSIZE);
        RETURN;
    END_IF;
    IF pSockAddr = 0 OR diSockAddrSize < AddressSize THEN
        Answer(pResult, Errors.ERR_PARAMETER);
        RETURN;
    END_IF;
    IF pSockAddr^.sin_family <> SOCKET_AF_INET THEN
        Answer(pResult, Errors.ERR_SOCK_AFUNSUPPORTED);
        RETURN;
    END_IF;
    IF NOT HostText(pSockAddr^.sin_addr, host) THEN
        Answer(pResult, Errors.ERR_SOCK_HOSTNOTFOUND);
        RETURN;
    END_IF;
    Intake(n);
    IF Info[n].Failed THEN
        code := Info[n].FailCode;
        Info[n].PendingError := 0;
    ELSIF Info[n].SendFailed THEN
        code := Info[n].SendFailCode;
        Info[n].SendFailed := FALSE;
        Info[n].PendingError := 0;
    ELSIF NOT Info[n].Enabled THEN
        (* The first call opens the socket, which the runtime does between the scans (D7). *)
        Info[n].Bound := TRUE;
        Info[n].Enabled := TRUE;
        code := Errors.ERR_SOCK_WOULDBLOCK;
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
    size := __XINT_TO_DINT(diBufferSize);
    FOR i := 0 TO size - 1 DO
        Tx[n][i] := pbyBuffer[i];
    END_FOR;
    Info[n].PeerHost := host;
    Info[n].PeerPort := HostPort(pSockAddr^.sin_port);
    Info[n].Placed := size;
    Drive(n, TRUE, DINT_TO_UDINT(size));
    Answer(pResult, Errors.ERR_OK);
    SysSockSendTo := diBufferSize;
END_FUNCTION

(* Takes the oldest datagram that arrived and the program has not taken, with its sender, cut to the
   buffer: the rest of a longer datagram is dropped. A datagram of no bytes answers 0 with ERR_OK and
   its sender. *)
FUNCTION SysSockRecvFrom : __XINT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    pbyBuffer : POINTER TO BYTE;
    diBufferSize : __XINT;
    diFlags : DINT;
    pSockAddr : POINTER TO SOCKADDRESS;
    diSockAddrSize : DINT;
    pResult : POINTER TO RTS_IEC_RESULT;
END_VAR
VAR
    n : INT;
    first : INT;
    size : DINT;
    i : DINT;
    code : UDINT;
END_VAR
    SysSockRecvFrom := 0;
    n := Prepare(hSocket, pbyBuffer, diBufferSize, diFlags, pResult, 'SysSockRecvFrom', SlotKind#Datagram);
    IF n = 0 THEN
        RETURN;
    END_IF;
    Intake(n);
    IF Info[n].Failed THEN
        code := Info[n].FailCode;
        Info[n].PendingError := 0;
    ELSIF Info[n].SendFailed THEN
        code := Info[n].SendFailCode;
        Info[n].SendFailed := FALSE;
        Info[n].PendingError := 0;
    ELSIF NOT Info[n].Enabled THEN
        Info[n].Bound := TRUE;
        Info[n].Enabled := TRUE;
        code := Errors.ERR_SOCK_WOULDBLOCK;
    ELSIF Info[n].DgCount > 0 THEN
        code := Errors.ERR_OK;
    ELSE
        code := Errors.ERR_SOCK_WOULDBLOCK;
    END_IF;
    IF code <> Errors.ERR_OK THEN
        Drive(n, FALSE, 0);
        Answer(pResult, code);
        RETURN;
    END_IF;
    first := Info[n].DgHead;
    IF diBufferSize < DINT_TO___XINT(Queued[n][first].Length) THEN
        size := __XINT_TO_DINT(diBufferSize);
    ELSE
        size := Queued[n][first].Length;
    END_IF;
    FOR i := 0 TO size - 1 DO
        pbyBuffer[i] := Hold[n][Info[n].HoldPos + i];
    END_FOR;
    FillAddress(Queued[n][first].Host, Queued[n][first].Port, pSockAddr, 0);
    Dequeue(n);
    Drive(n, FALSE, 0);
    Answer(pResult, Errors.ERR_OK);
    SysSockRecvFrom := DINT_TO___XINT(size);
END_FUNCTION

END_NAMESPACE
