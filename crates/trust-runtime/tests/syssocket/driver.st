(* A CODESYS program that the tests drive: each scan it makes the one SysSock call that `cmd`
   names (specification 49 §14), with the arguments the test put in its variables, and leaves what
   the call answered in `code`, `count` and `valid`. It is written as a CODESYS program is,
   against the names CODESYS gives: no name of the SysSocket layer's own. It also holds a
   Comm.UdpSocket, which the test of SysSockSendTo compares it with. *)
PROGRAM Main
VAR
    cmd : INT;
    slot : INT;
    target : INT;
    family : INT := 2;
    kind : DINT := 1;
    proto : DINT := 0;
    ip : UDINT := 16#7F000001;
    port : UINT;
    size : DINT;
    flags : DINT;
    value : DINT;
    level : DINT;
    option : DINT;
    backlog : DINT;
    seconds : DINT;
    msg : STRING[80];
    h : ARRAY[0..19] OF RTS_IEC_HANDLE;
    addr : SOCKADDRESS;
    peer : SOCKADDRESS;
    fromSize : DINT;
    res : RTS_IEC_RESULT;
    got : __XINT;
    code : UDINT;
    count : DINT;
    valid : BOOL;
    fromIp : UDINT;
    fromPort : UINT;
    number : UDINT;
    ready : DINT;
    rfds : SOCKET_FD_SET;
    wfds : SOCKET_FD_SET;
    efds : SOCKET_FD_SET;
    tv : SOCKET_TIMEVAL;
    rxbuf : ARRAY[0..8191] OF BYTE;
    txbuf : ARRAY[0..8191] OF BYTE;
    text : POINTER TO BYTE;
    i : DINT;
    u : Comm.UdpSocket;
    u_enable : BOOL;
    u_host : STRING[80];
    u_port : UINT;
    u_send : BOOL;
    u_length : UDINT;
    u_rx : ARRAY[0..15] OF BYTE;
    u_tx : ARRAY[0..15] OF BYTE := [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
END_VAR
    addr.sin_family := family;
    addr.sin_port := WORD_TO_UINT(SysSockHtons(UINT_TO_WORD(port)));
    addr.sin_addr.ulAddr := SysSockHtonl(ip);
    res := 0;
    got := 0;
    CASE cmd OF
        1:  (* SysSockCreate *)
            h[slot] := SysSockCreate(family, kind, proto, ADR(res));
            valid := h[slot] <> RTS_INVALID_HANDLE;
        2:  (* SysSockClose *)
            res := SysSockClose(h[slot]);
        3:  (* SysSockIoctl, the command in `option` *)
            res := SysSockIoctl(h[slot], option, ADR(value));
        4:  (* SysSockConnect *)
            res := SysSockConnect(h[slot], ADR(addr), SIZEOF(addr));
        5:  (* SysSockBind *)
            res := SysSockBind(h[slot], ADR(addr), SIZEOF(addr));
        6:  (* SysSockListen *)
            res := SysSockListen(h[slot], backlog);
        7:  (* SysSockAccept, the client's handle into h[target] *)
            fromSize := 0;
            h[target] := SysSockAccept(h[slot], ADR(peer), ADR(fromSize), ADR(res));
            valid := h[target] <> RTS_INVALID_HANDLE;
            fromIp := SysSockNtohl(peer.sin_addr.ulAddr);
            fromPort := WORD_TO_UINT(SysSockNtohs(UINT_TO_WORD(peer.sin_port)));
        8:  (* SysSockSend of txbuf *)
            got := SysSockSend(h[slot], ADR(txbuf), size, flags, ADR(res));
        9:  (* SysSockRecv into rxbuf *)
            got := SysSockRecv(h[slot], ADR(rxbuf), size, flags, ADR(res));
        10: (* SysSockSendTo of txbuf *)
            got := SysSockSendTo(h[slot], ADR(txbuf), size, flags, ADR(addr), SIZEOF(addr), ADR(res));
        11: (* SysSockRecvFrom into rxbuf *)
            got := SysSockRecvFrom(h[slot], ADR(rxbuf), size, flags, ADR(peer), SIZEOF(peer), ADR(res));
            fromIp := SysSockNtohl(peer.sin_addr.ulAddr);
            fromPort := WORD_TO_UINT(SysSockNtohs(UINT_TO_WORD(peer.sin_port)));
        12: (* SysSockSetOption *)
            res := SysSockSetOption(h[slot], level, option, ADR(value), 4);
        13: (* SysSockGetOption *)
            res := SysSockGetOption(h[slot], level, option, ADR(value), ADR(size));
        14: (* empty the three sets *)
            res := SysSockFdZero(rfds);
            res := SysSockFdZero(wfds);
            res := SysSockFdZero(efds);
        15: res := SysSockFdInit(h[slot], rfds);
        16: res := SysSockFdInit(h[slot], wfds);
        17: res := SysSockFdInit(h[slot], efds);
        18: (* SysSockSelect over the sets, the timeout `seconds` *)
            tv.tv_sec := seconds;
            tv.tv_usec := 0;
            res := SysSockSelect(64, ADR(rfds), ADR(wfds), ADR(efds), ADR(tv), ADR(ready));
        19: (* SysSockFdIsset of h[slot] in the three sets: bit 0 read, 1 write, 2 except *)
            value := 0;
            IF SysSockFdIsset(h[slot], rfds) THEN value := value + 1; END_IF;
            IF SysSockFdIsset(h[slot], wfds) THEN value := value + 2; END_IF;
            IF SysSockFdIsset(h[slot], efds) THEN value := value + 4; END_IF;
        20: (* SysSockGetPeerName *)
            res := SysSockGetPeerName(h[slot], ADR(peer), ADR(fromSize));
            fromIp := SysSockNtohl(peer.sin_addr.ulAddr);
            fromPort := WORD_TO_UINT(SysSockNtohs(UINT_TO_WORD(peer.sin_port)));
        21: (* SysSockGetSockName *)
            res := SysSockGetSockName(h[slot], ADR(peer), ADR(fromSize));
            fromIp := SysSockNtohl(peer.sin_addr.ulAddr);
            fromPort := WORD_TO_UINT(SysSockNtohs(UINT_TO_WORD(peer.sin_port)));
        22: (* SysSockShutdown *)
            res := SysSockShutdown(h[slot], value);
        23: (* the bytes of `msg` into txbuf, and their number into size *)
            text := ADR(msg);
            size := LEN(msg);
            FOR i := 0 TO size - 1 DO
                txbuf[i] := text[i];
            END_FOR;
        24: (* the pattern byte i of a message, (i * 7 + 3) MOD 251, size of them, into txbuf *)
            FOR i := 0 TO size - 1 DO
                txbuf[i] := DINT_TO_BYTE((i * 7 + 3) MOD 251);
            END_FOR;
        25: (* SysSockInetAddr of `msg` *)
            res := SysSockInetAddr(msg, ADR(number));
            peer.sin_addr.ulAddr := number;
            fromIp := SysSockNtohl(peer.sin_addr.ulAddr);
        26: (* SysSockInetNtoa of `ip`, given in host order, into `msg` *)
            peer.sin_addr.ulAddr := SysSockHtonl(ip);
            res := SysSockInetNtoa(ADR(peer.sin_addr), msg, 16);
        27: (* SysSockHtons and SysSockHtonl of `port` and `ip`, into `fromPort` and `fromIp` *)
            fromPort := WORD_TO_UINT(SysSockHtons(UINT_TO_WORD(port)));
            fromIp := SysSockHtonl(ip);
    END_CASE;
    code := res;
    count := __XINT_TO_DINT(got);
    cmd := 0;
    u(Enable := u_enable, RemoteHost := u_host, RemotePort := u_port, TxLength := u_length,
      Send := u_send, RxBuffer := u_rx, TxBuffer := u_tx);
END_PROGRAM
