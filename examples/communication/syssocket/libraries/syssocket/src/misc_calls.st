(* The other SysSock calls (specification 49 §14 items 4 and 9): the socket's mode and options, select
   and its sets, the socket's names, and the conversions of addresses and byte order. Those that
   wait for the network are refused (item 5); none of them waits. *)
NAMESPACE SysSocket

(* Sets a socket's mode: SOCKET_FIONBIO with a value other than 0 makes it non-blocking, and
   SOCKET_FIONREAD gives the bytes, or the datagram's length, that a read could take now. *)
FUNCTION SysSockIoctl : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    diCommand : DINT;
    pdiParameter : POINTER TO DINT;
END_VAR
VAR
    n : INT;
END_VAR
    n := Lookup(hSocket);
    IF n = 0 THEN
        SysSockIoctl := Errors.ERR_SOCK_NOTSOCKET;
        RETURN;
    END_IF;
    IF pdiParameter = 0 THEN
        SysSockIoctl := Errors.ERR_PARAMETER;
        RETURN;
    END_IF;
    IF diCommand = SOCKET_FIONBIO THEN
        Info[n].NonBlocking := pdiParameter^ <> 0;
        SysSockIoctl := Errors.ERR_OK;
    ELSIF diCommand = SOCKET_FIONREAD THEN
        Poll(n);
        pdiParameter^ := 0;
        IF Info[n].Kind = SlotKind#Stream THEN
            pdiParameter^ := Info[n].HoldLen - Info[n].HoldPos;
        ELSIF Info[n].Kind = SlotKind#Datagram AND Info[n].DgCount > 0 THEN
            pdiParameter^ := Queued[n][Info[n].DgHead].Length;
        END_IF;
        SysSockIoctl := Errors.ERR_OK;
    ELSE
        SysSockIoctl := Errors.ERR_NOT_SUPPORTED;
    END_IF;
END_FUNCTION

(* Sets an option. SOCKET_SO_KEEPALIVE switches the block's keep-alive probes on (T#30s) or off; the
   options that no block needs are accepted and change nothing. *)
FUNCTION SysSockSetOption : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    diLevel : DINT;
    diOption : DINT;
    pdiOptionValue : POINTER TO DINT;
    diOptionLen : DINT;
END_VAR
VAR
    n : INT;
END_VAR
    n := Lookup(hSocket);
    IF n = 0 THEN
        SysSockSetOption := Errors.ERR_SOCK_NOTSOCKET;
        RETURN;
    END_IF;
    SysSockSetOption := Errors.ERR_NOT_SUPPORTED;
    IF diLevel = SOCKET_SOL THEN
        IF diOption = SOCKET_SO_KEEPALIVE THEN
            IF pdiOptionValue = 0 THEN
                SysSockSetOption := Errors.ERR_PARAMETER;
            ELSE
                IF pdiOptionValue^ <> 0 THEN
                    Info[n].KeepAlive := T#30s;
                ELSE
                    Info[n].KeepAlive := T#0s;
                END_IF;
                SysSockSetOption := Errors.ERR_OK;
            END_IF;
        ELSIF diOption = SOCKET_SO_REUSEADDR OR diOption = SOCKET_SO_REUSEPORT OR diOption = SOCKET_SO_BROADCAST
            OR diOption = SOCKET_SO_LINGER OR diOption = SOCKET_SO_SNDBUF OR diOption = SOCKET_SO_RCVBUF
            OR diOption = SOCKET_SO_SNDTIMEO OR diOption = SOCKET_SO_RCVTIMEO THEN
            SysSockSetOption := Errors.ERR_OK;
        END_IF;
    ELSIF diLevel = SOCKET_IPPROTO_TCP AND diOption = SOCKET_TCP_NODELAY THEN
        SysSockSetOption := Errors.ERR_OK;
    END_IF;
END_FUNCTION

(* Gives an option: SOCKET_SO_ERROR, the failure that no call has answered yet (0 for none), and
   SOCKET_SO_TYPE. *)
FUNCTION SysSockGetOption : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    diLevel : DINT;
    diOption : DINT;
    pdiOptionValue : POINTER TO DINT;
    pdiOptionLen : POINTER TO DINT;
END_VAR
VAR
    n : INT;
END_VAR
    n := Lookup(hSocket);
    IF n = 0 THEN
        SysSockGetOption := Errors.ERR_SOCK_NOTSOCKET;
        RETURN;
    END_IF;
    IF pdiOptionValue = 0 THEN
        SysSockGetOption := Errors.ERR_PARAMETER;
        RETURN;
    END_IF;
    SysSockGetOption := Errors.ERR_NOT_SUPPORTED;
    IF diLevel = SOCKET_SOL AND diOption = SOCKET_SO_ERROR THEN
        Poll(n);
        pdiOptionValue^ := UDINT_TO_DINT(Info[n].PendingError);
        Info[n].PendingError := 0;
        SysSockGetOption := Errors.ERR_OK;
    ELSIF diLevel = SOCKET_SOL AND diOption = SOCKET_SO_TYPE THEN
        IF Info[n].Kind = SlotKind#Datagram THEN
            pdiOptionValue^ := SOCKET_DGRAM;
        ELSE
            pdiOptionValue^ := SOCKET_STREAM;
        END_IF;
        SysSockGetOption := Errors.ERR_OK;
    END_IF;
    IF SysSockGetOption = Errors.ERR_OK AND pdiOptionLen <> 0 THEN
        pdiOptionLen^ := 4;
    END_IF;
END_FUNCTION

(* Shuts a socket down. Both directions are accepted, and the close that follows ends the socket; no
   block closes one direction only. *)
FUNCTION SysSockShutdown : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    diHow : DINT;
END_VAR
    IF Lookup(hSocket) = 0 THEN
        SysSockShutdown := Errors.ERR_SOCK_NOTSOCKET;
    ELSIF diHow = SOCKET_SD_BOTH THEN
        SysSockShutdown := Errors.ERR_OK;
    ELSIF diHow = SOCKET_SD_RECEIVE OR diHow = SOCKET_SD_SEND THEN
        SysSockShutdown := Errors.ERR_NOT_SUPPORTED;
    ELSE
        SysSockShutdown := Errors.ERR_PARAMETER;
    END_IF;
END_FUNCTION

(* The address and port of the peer of a connected stream socket; of a client, those that the program
   connected to. *)
FUNCTION SysSockGetPeerName : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    pSockAddr : POINTER TO SOCKADDRESS;
    pdiSockAddrSize : POINTER TO DINT;
END_VAR
VAR
    n : INT;
END_VAR
    n := Lookup(hSocket);
    IF n = 0 THEN
        SysSockGetPeerName := Errors.ERR_SOCK_NOTSOCKET;
        RETURN;
    END_IF;
    IF pSockAddr = 0 THEN
        SysSockGetPeerName := Errors.ERR_PARAMETER;
        RETURN;
    END_IF;
    Poll(n);
    IF Info[n].Kind <> SlotKind#Stream OR NOT Info[n].Connected THEN
        SysSockGetPeerName := Errors.ERR_SOCK_NOTCONNECTED;
    ELSIF Info[n].Server THEN
        FillAddress(Info[n].ClientHost, Info[n].ClientPort, pSockAddr, pdiSockAddrSize);
        SysSockGetPeerName := Errors.ERR_OK;
    ELSE
        FillNumber(Info[n].PeerAddr, Info[n].PeerPort, pSockAddr, pdiSockAddrSize);
        SysSockGetPeerName := Errors.ERR_OK;
    END_IF;
END_FUNCTION

(* The local address and port that a socket was bound to. A connection that no bind named has a port
   that the network chose, which no block gives. *)
FUNCTION SysSockGetSockName : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    pSockAddr : POINTER TO SOCKADDRESS;
    pdiSockAddrSize : POINTER TO DINT;
END_VAR
VAR
    n : INT;
END_VAR
    n := Lookup(hSocket);
    IF n = 0 THEN
        SysSockGetSockName := Errors.ERR_SOCK_NOTSOCKET;
    ELSIF pSockAddr = 0 THEN
        SysSockGetSockName := Errors.ERR_PARAMETER;
    ELSIF NOT Info[n].Bound THEN
        SysSockGetSockName := Errors.ERR_NOT_SUPPORTED;
    ELSE
        FillAddress(Info[n].BindHost, Info[n].BindPort, pSockAddr, pdiSockAddrSize);
        SysSockGetSockName := Errors.ERR_OK;
    END_IF;
END_FUNCTION

(* Says which of the sockets in the sets are ready, and leaves only those in each set, without waiting
   (§14 item 9): a timeout is taken as 0, and one that waits without end is refused. *)
FUNCTION SysSockSelect : RTS_IEC_RESULT
VAR_INPUT
    diWidth : DINT;
    pfdRead : POINTER TO SOCKET_FD_SET;
    pfdWrite : POINTER TO SOCKET_FD_SET;
    pfdExcept : POINTER TO SOCKET_FD_SET;
    ptvTimeout : POINTER TO SOCKET_TIMEVAL;
    pdiReady : POINTER TO DINT;
END_VAR
VAR
    ready : DINT;
END_VAR
    IF ptvTimeout = 0 THEN
        RefuseSelect(pfdRead, pfdWrite, pfdExcept);
        SysSockSelect := Errors.ERR_NOT_SUPPORTED;
        RETURN;
    END_IF;
    IF ptvTimeout^.tv_sec < 0 OR ptvTimeout^.tv_usec < 0 THEN
        RefuseSelect(pfdRead, pfdWrite, pfdExcept);
        SysSockSelect := Errors.ERR_NOT_SUPPORTED;
        RETURN;
    END_IF;
    ready := FilterSet(pfdRead, 1) + FilterSet(pfdWrite, 2) + FilterSet(pfdExcept, 3);
    IF pdiReady <> 0 THEN
        pdiReady^ := ready;
    END_IF;
    IF ready > 0 THEN
        SysSockSelect := Errors.ERR_OK;
    ELSE
        SysSockSelect := Errors.ERR_SOCK_TIMEDOUT;
    END_IF;
END_FUNCTION

(* Empties a set. *)
FUNCTION SysSockFdZero : RTS_IEC_RESULT
VAR_IN_OUT
    pfs : SOCKET_FD_SET;
END_VAR
VAR
    i : INT;
END_VAR
    FOR i := 0 TO 63 DO
        pfs.fd_array[i] := 0;
    END_FOR;
    pfs.fd_count := 0;
    SysSockFdZero := Errors.ERR_OK;
END_FUNCTION

(* Adds a socket to a set, once. *)
FUNCTION SysSockFdInit : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
END_VAR
VAR_IN_OUT
    pfs : SOCKET_FD_SET;
END_VAR
VAR
    i : DINT;
END_VAR
    IF hSocket = 0 THEN
        SysSockFdInit := Errors.ERR_PARAMETER;
        RETURN;
    END_IF;
    FOR i := 0 TO UDINT_TO_DINT(pfs.fd_count) - 1 DO
        IF pfs.fd_array[i] = hSocket THEN
            SysSockFdInit := Errors.ERR_OK;
            RETURN;
        END_IF;
    END_FOR;
    IF pfs.fd_count >= 64 THEN
        SysSockFdInit := Errors.ERR_NOBUFFER;
        RETURN;
    END_IF;
    pfs.fd_array[pfs.fd_count] := hSocket;
    pfs.fd_count := pfs.fd_count + 1;
    SysSockFdInit := Errors.ERR_OK;
END_FUNCTION

(* Whether a socket is in a set. *)
FUNCTION SysSockFdIsset : BOOL
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
END_VAR
VAR_IN_OUT
    pfs : SOCKET_FD_SET;
END_VAR
VAR
    i : DINT;
END_VAR
    SysSockFdIsset := FALSE;
    IF hSocket = 0 THEN
        RETURN;
    END_IF;
    FOR i := 0 TO UDINT_TO_DINT(pfs.fd_count) - 1 DO
        IF pfs.fd_array[i] = hSocket THEN
            SysSockFdIsset := TRUE;
            RETURN;
        END_IF;
    END_FOR;
END_FUNCTION

(* Reads a dotted address into the number, in network byte order, that SOCKADDRESS holds. *)
FUNCTION SysSockInetAddr : RTS_IEC_RESULT
VAR_INPUT
    szIPAddress : STRING[255];
    pInAddr : POINTER TO UDINT;
END_VAR
VAR
    addr : INADDR;
END_VAR
    IF pInAddr = 0 OR NOT ParseAddress(szIPAddress, addr) THEN
        SysSockInetAddr := Errors.ERR_PARAMETER;
        RETURN;
    END_IF;
    pInAddr^ := addr.ulAddr;
    SysSockInetAddr := Errors.ERR_OK;
END_FUNCTION

(* Writes an address as dotted text into a variable of at least 16 bytes, its final 0 among them. *)
FUNCTION SysSockInetNtoa : RTS_IEC_RESULT
VAR_INPUT
    pInAddr : POINTER TO INADDR;
END_VAR
VAR_IN_OUT
    szIPADDR : STRING;
END_VAR
VAR_INPUT
    diIPAddrSize : DINT;
END_VAR
    IF pInAddr = 0 OR diIPAddrSize < 16 THEN
        SysSockInetNtoa := Errors.ERR_PARAMETER;
        RETURN;
    END_IF;
    szIPADDR := DottedText(pInAddr^);
    SysSockInetNtoa := Errors.ERR_OK;
END_FUNCTION

(* The byte order of the network, big-endian, from the target's, little-endian on every target of
   truST, and back. *)
FUNCTION SysSockHtons : WORD
VAR_INPUT
    usHost : WORD;
END_VAR
    SysSockHtons := SHL(usHost, 8) OR SHR(usHost, 8);
END_FUNCTION

(* A 16-bit number that arrived in network byte order, in the byte order of this device. *)
FUNCTION SysSockNtohs : WORD
VAR_INPUT
    usNet : WORD;
END_VAR
    SysSockNtohs := SHL(usNet, 8) OR SHR(usNet, 8);
END_FUNCTION

(* A 32-bit number of this device in network byte order. *)
FUNCTION SysSockHtonl : UDINT
VAR_INPUT
    ulHost : UDINT;
END_VAR
VAR
    d : DWORD;
END_VAR
    d := UDINT_TO_DWORD(ulHost);
    SysSockHtonl := DWORD_TO_UDINT(SHL(d AND DWORD#16#000000FF, 24) OR SHL(d AND DWORD#16#0000FF00, 8)
        OR SHR(d AND DWORD#16#00FF0000, 8) OR SHR(d, 24));
END_FUNCTION

(* A 32-bit number that arrived in network byte order, in the byte order of this device. *)
FUNCTION SysSockNtohl : UDINT
VAR_INPUT
    ulNet : UDINT;
END_VAR
VAR
    d : DWORD;
END_VAR
    d := UDINT_TO_DWORD(ulNet);
    SysSockNtohl := DWORD_TO_UDINT(SHL(d AND DWORD#16#000000FF, 24) OR SHL(d AND DWORD#16#0000FF00, 8)
        OR SHR(d AND DWORD#16#00FF0000, 8) OR SHR(d, 24));
END_FUNCTION

END_NAMESPACE
