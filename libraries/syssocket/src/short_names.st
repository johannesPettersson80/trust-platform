(* The names of CODESYS's socket libraries without a namespace in front (specification 49 §14 item 1):
   CODESYS code may write SysSocket.SysSockSend or SysSockSend. Each name here is the element of the
   same name in SysSocket, SysTypes or CmpErrors. *)

TYPE
    RTS_IEC_HANDLE : SysTypes.RTS_IEC_HANDLE;
    RTS_IEC_RESULT : SysTypes.RTS_IEC_RESULT;
    UDINT_IN_BYTES : SysSocket.UDINT_IN_BYTES;
    UDINT_IN_WORDS : SysSocket.UDINT_IN_WORDS;
    INADDR : SysSocket.INADDR;
    SOCKADDRESS : SysSocket.SOCKADDRESS;
    SOCK_HOSTENT : SysSocket.SOCK_HOSTENT;
    SOCKET_FD_SET : SysSocket.SOCKET_FD_SET;
    SOCKET_TIMEVAL : SysSocket.SOCKET_TIMEVAL;
END_TYPE

VAR_GLOBAL CONSTANT
    RTS_INVALID_HANDLE : RTS_IEC_HANDLE := SysTypes.RTS_INVALID_HANDLE;
    SOCKET_AF_INET : INT := SysSocket.SOCKET_AF_INET;
    SOCKET_STREAM : DINT := SysSocket.SOCKET_STREAM;
    SOCKET_DGRAM : DINT := SysSocket.SOCKET_DGRAM;
    SOCKET_RAW : DINT := SysSocket.SOCKET_RAW;
    SOCKET_IPPROTO_IP : DINT := SysSocket.SOCKET_IPPROTO_IP;
    SOCKET_IPPROTO_TCP : DINT := SysSocket.SOCKET_IPPROTO_TCP;
    SOCKET_IPPROTO_UDP : DINT := SysSocket.SOCKET_IPPROTO_UDP;
    SOCKET_SOL : DINT := SysSocket.SOCKET_SOL;
    SOCKET_SO_REUSEADDR : DINT := SysSocket.SOCKET_SO_REUSEADDR;
    SOCKET_SO_KEEPALIVE : DINT := SysSocket.SOCKET_SO_KEEPALIVE;
    SOCKET_SO_BROADCAST : DINT := SysSocket.SOCKET_SO_BROADCAST;
    SOCKET_SO_LINGER : DINT := SysSocket.SOCKET_SO_LINGER;
    SOCKET_SO_REUSEPORT : DINT := SysSocket.SOCKET_SO_REUSEPORT;
    SOCKET_SO_SNDBUF : DINT := SysSocket.SOCKET_SO_SNDBUF;
    SOCKET_SO_RCVBUF : DINT := SysSocket.SOCKET_SO_RCVBUF;
    SOCKET_SO_SNDTIMEO : DINT := SysSocket.SOCKET_SO_SNDTIMEO;
    SOCKET_SO_RCVTIMEO : DINT := SysSocket.SOCKET_SO_RCVTIMEO;
    SOCKET_SO_ERROR : DINT := SysSocket.SOCKET_SO_ERROR;
    SOCKET_SO_TYPE : DINT := SysSocket.SOCKET_SO_TYPE;
    SOCKET_TCP_NODELAY : DINT := SysSocket.SOCKET_TCP_NODELAY;
    SOCKET_INADDR_ANY : UDINT := SysSocket.SOCKET_INADDR_ANY;
    SOCKET_INADDR_LOOPBACK : UDINT := SysSocket.SOCKET_INADDR_LOOPBACK;
    SOCKET_INADDR_BROADCAST : UDINT := SysSocket.SOCKET_INADDR_BROADCAST;
    SOCKET_INADDR_NONE : UDINT := SysSocket.SOCKET_INADDR_NONE;
    SOCKET_MSG_NONE : DINT := SysSocket.SOCKET_MSG_NONE;
    SOCKET_MSG_OOB : DINT := SysSocket.SOCKET_MSG_OOB;
    SOCKET_MSG_PEEK : DINT := SysSocket.SOCKET_MSG_PEEK;
    SOCKET_MSG_DONTROUTE : DINT := SysSocket.SOCKET_MSG_DONTROUTE;
    SOCKET_MSG_DONTWAIT : DINT := SysSocket.SOCKET_MSG_DONTWAIT;
    SOCKET_FIONREAD : DINT := SysSocket.SOCKET_FIONREAD;
    SOCKET_FIONBIO : DINT := SysSocket.SOCKET_FIONBIO;
    SOCKET_SD_RECEIVE : DINT := SysSocket.SOCKET_SD_RECEIVE;
    SOCKET_SD_SEND : DINT := SysSocket.SOCKET_SD_SEND;
    SOCKET_SD_BOTH : DINT := SysSocket.SOCKET_SD_BOTH;
    SOCKET_FD_SETSIZE : DINT := SysSocket.SOCKET_FD_SETSIZE;
END_VAR

NAMESPACE Errors
{attribute 'qualified_only'}
VAR_GLOBAL CONSTANT
    ERR_OK : UDINT := CmpErrors.Errors.ERR_OK;
    ERR_FAILED : UDINT := CmpErrors.Errors.ERR_FAILED;
    ERR_PARAMETER : UDINT := CmpErrors.Errors.ERR_PARAMETER;
    ERR_TIMEOUT : UDINT := CmpErrors.Errors.ERR_TIMEOUT;
    ERR_NOBUFFER : UDINT := CmpErrors.Errors.ERR_NOBUFFER;
    ERR_NOTIMPLEMENTED : UDINT := CmpErrors.Errors.ERR_NOTIMPLEMENTED;
    ERR_INVALID_HANDLE : UDINT := CmpErrors.Errors.ERR_INVALID_HANDLE;
    ERR_NOT_SUPPORTED : UDINT := CmpErrors.Errors.ERR_NOT_SUPPORTED;
    ERR_SECURITY_CHECKS_FAILED : UDINT := CmpErrors.Errors.ERR_SECURITY_CHECKS_FAILED;
    ERR_SOCK_NOTINITIALIZED : UDINT := CmpErrors.Errors.ERR_SOCK_NOTINITIALIZED;
    ERR_SOCK_NOTSOCKET : UDINT := CmpErrors.Errors.ERR_SOCK_NOTSOCKET;
    ERR_SOCK_AFUNSUPPORTED : UDINT := CmpErrors.Errors.ERR_SOCK_AFUNSUPPORTED;
    ERR_SOCK_PROTOUNSUPPORTED : UDINT := CmpErrors.Errors.ERR_SOCK_PROTOUNSUPPORTED;
    ERR_SOCK_NOBUFFER : UDINT := CmpErrors.Errors.ERR_SOCK_NOBUFFER;
    ERR_SOCK_WOULDBLOCK : UDINT := CmpErrors.Errors.ERR_SOCK_WOULDBLOCK;
    ERR_SOCK_ADDRINUSE : UDINT := CmpErrors.Errors.ERR_SOCK_ADDRINUSE;
    ERR_SOCK_ADDRNOTAVAILABLE : UDINT := CmpErrors.Errors.ERR_SOCK_ADDRNOTAVAILABLE;
    ERR_SOCK_CONNREFUSED : UDINT := CmpErrors.Errors.ERR_SOCK_CONNREFUSED;
    ERR_SOCK_TIMEDOUT : UDINT := CmpErrors.Errors.ERR_SOCK_TIMEDOUT;
    ERR_SOCK_HOSTNOTFOUND : UDINT := CmpErrors.Errors.ERR_SOCK_HOSTNOTFOUND;
    ERR_SOCK_HOSTUNREACHABLE : UDINT := CmpErrors.Errors.ERR_SOCK_HOSTUNREACHABLE;
    ERR_SOCK_ISCONNECTED : UDINT := CmpErrors.Errors.ERR_SOCK_ISCONNECTED;
    ERR_SOCK_NOTCONNECTED : UDINT := CmpErrors.Errors.ERR_SOCK_NOTCONNECTED;
    ERR_SOCK_SHUTDOWN : UDINT := CmpErrors.Errors.ERR_SOCK_SHUTDOWN;
    ERR_SOCK_MSGSIZE : UDINT := CmpErrors.Errors.ERR_SOCK_MSGSIZE;
    ERR_SOCK_CLOSED : UDINT := CmpErrors.Errors.ERR_SOCK_CLOSED;
END_VAR
END_NAMESPACE

(* A new socket: a stream of TCP or a datagram socket of UDP, blocking until SysSockIoctl says
   otherwise. *)
FUNCTION SysSockCreate : RTS_IEC_HANDLE
VAR_INPUT
    iAddressFamily : INT;
    diType : DINT;
    diProtocol : DINT;
    pResult : POINTER TO RTS_IEC_RESULT;
END_VAR
    SysSockCreate := SysSocket.SysSockCreate(iAddressFamily, diType, diProtocol, pResult);
END_FUNCTION

(* Closes a socket: the runtime closes its connection or its socket between the scans, and the slot
   is free again once the block has been written. *)
FUNCTION SysSockClose : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
END_VAR
    SysSockClose := SysSocket.SysSockClose(hSocket);
END_FUNCTION

(* Gives a socket its local address: a datagram socket opens on it, and a stream socket keeps it
   for SysSockListen. *)
FUNCTION SysSockBind : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    pSockAddr : POINTER TO SOCKADDRESS;
    diSockAddrSize : DINT;
END_VAR
    SysSockBind := SysSocket.SysSockBind(hSocket, pSockAddr, diSockAddrSize);
END_FUNCTION

(* Connects a stream socket to an address, one call after the other until it answers: the first
   call starts the connection and answers ERR_SOCK_WOULDBLOCK, and each later one answers by what
   the runtime has done, ERR_SOCK_WOULDBLOCK while it connects, ERR_OK once it is connected, or why
   it failed. *)
FUNCTION SysSockConnect : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    pSockAddr : POINTER TO SOCKADDRESS;
    diSockAddrSize : DINT;
END_VAR
    SysSockConnect := SysSocket.SysSockConnect(hSocket, pSockAddr, diSockAddrSize);
END_FUNCTION

(* Turns a bound stream socket into a listener, which keeps up to the backlog of slots, at most
   MaxWaiting, waiting for clients on its address and port. *)
FUNCTION SysSockListen : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    diMaxConnections : DINT;
END_VAR
    SysSockListen := SysSocket.SysSockListen(hSocket, diMaxConnections);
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
    SysSockAccept := SysSocket.SysSockAccept(hSocket, pSockAddr, pdiSockAddrSize, pResult);
END_FUNCTION

(* Sends bytes of a connected stream socket: as many as Tx has room for behind those of this scan's
   earlier sends, which the call answers. *)
FUNCTION SysSockSend : __XINT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    pbyBuffer : POINTER TO BYTE;
    diBufferSize : __XINT;
    diFlags : DINT;
    pResult : POINTER TO RTS_IEC_RESULT;
END_VAR
    SysSockSend := SysSocket.SysSockSend(hSocket, pbyBuffer, diBufferSize, diFlags, pResult);
END_FUNCTION

(* Takes bytes of a stream socket, in the order they arrived: up to what the buffer holds of those
   the runtime has written, which the call answers. *)
FUNCTION SysSockRecv : __XINT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    pbyBuffer : POINTER TO BYTE;
    diBufferSize : __XINT;
    diFlags : DINT;
    pResult : POINTER TO RTS_IEC_RESULT;
END_VAR
    SysSockRecv := SysSocket.SysSockRecv(hSocket, pbyBuffer, diBufferSize, diFlags, pResult);
END_FUNCTION

(* Sends one datagram of up to BatchSize bytes to an address, one in a scan. *)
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
    SysSockSendTo := SysSocket.SysSockSendTo(hSocket, pbyBuffer, diBufferSize, diFlags, pSockAddr, diSockAddrSize, pResult);
END_FUNCTION

(* Takes the oldest datagram that arrived and the program has not taken, with its sender, cut to
   the buffer: the rest of a longer datagram is dropped. *)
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
    SysSockRecvFrom := SysSocket.SysSockRecvFrom(hSocket, pbyBuffer, diBufferSize, diFlags, pSockAddr, diSockAddrSize, pResult);
END_FUNCTION

(* Gives the address of a host by its name, without waiting for a name server (§14 item 11, D16):
   an address of four numbers gives itself, and a name the address that stands for it. *)
FUNCTION SysSockGetHostByName : RTS_IEC_RESULT
VAR_INPUT
    szHostName : STRING[255];
    pHost : POINTER TO SOCK_HOSTENT;
END_VAR
    SysSockGetHostByName := SysSocket.SysSockGetHostByName(szHostName, pHost);
END_FUNCTION

(* Sets a socket's mode: SOCKET_FIONBIO with a value other than 0 makes it non-blocking, and
   SOCKET_FIONREAD gives the bytes, or the datagram's length, that a read could take now. *)
FUNCTION SysSockIoctl : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    diCommand : DINT;
    pdiParameter : POINTER TO DINT;
END_VAR
    SysSockIoctl := SysSocket.SysSockIoctl(hSocket, diCommand, pdiParameter);
END_FUNCTION

(* Sets an option. *)
FUNCTION SysSockSetOption : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    diLevel : DINT;
    diOption : DINT;
    pdiOptionValue : POINTER TO DINT;
    diOptionLen : DINT;
END_VAR
    SysSockSetOption := SysSocket.SysSockSetOption(hSocket, diLevel, diOption, pdiOptionValue, diOptionLen);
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
    SysSockGetOption := SysSocket.SysSockGetOption(hSocket, diLevel, diOption, pdiOptionValue, pdiOptionLen);
END_FUNCTION

(* Shuts a socket down. *)
FUNCTION SysSockShutdown : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    diHow : DINT;
END_VAR
    SysSockShutdown := SysSocket.SysSockShutdown(hSocket, diHow);
END_FUNCTION

(* The address and port of the peer of a connected stream socket; of a client, those that the
   program connected to. *)
FUNCTION SysSockGetPeerName : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    pSockAddr : POINTER TO SOCKADDRESS;
    pdiSockAddrSize : POINTER TO DINT;
END_VAR
    SysSockGetPeerName := SysSocket.SysSockGetPeerName(hSocket, pSockAddr, pdiSockAddrSize);
END_FUNCTION

(* The local address and port that a socket was bound to. *)
FUNCTION SysSockGetSockName : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
    pSockAddr : POINTER TO SOCKADDRESS;
    pdiSockAddrSize : POINTER TO DINT;
END_VAR
    SysSockGetSockName := SysSocket.SysSockGetSockName(hSocket, pSockAddr, pdiSockAddrSize);
END_FUNCTION

(* Says which of the sockets in the sets are ready, and leaves only those in each set, without
   waiting (§14 item 9): a timeout is taken as 0, and one that waits without end is refused. *)
FUNCTION SysSockSelect : RTS_IEC_RESULT
VAR_INPUT
    diWidth : DINT;
    pfdRead : POINTER TO SOCKET_FD_SET;
    pfdWrite : POINTER TO SOCKET_FD_SET;
    pfdExcept : POINTER TO SOCKET_FD_SET;
    ptvTimeout : POINTER TO SOCKET_TIMEVAL;
    pdiReady : POINTER TO DINT;
END_VAR
    SysSockSelect := SysSocket.SysSockSelect(diWidth, pfdRead, pfdWrite, pfdExcept, ptvTimeout, pdiReady);
END_FUNCTION

(* Empties a set. *)
FUNCTION SysSockFdZero : RTS_IEC_RESULT
VAR_IN_OUT
    pfs : SOCKET_FD_SET;
END_VAR
    SysSockFdZero := SysSocket.SysSockFdZero(pfs);
END_FUNCTION

(* Adds a socket to a set, once. *)
FUNCTION SysSockFdInit : RTS_IEC_RESULT
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
END_VAR
VAR_IN_OUT
    pfs : SOCKET_FD_SET;
END_VAR
    SysSockFdInit := SysSocket.SysSockFdInit(hSocket, pfs);
END_FUNCTION

(* Whether a socket is in a set. *)
FUNCTION SysSockFdIsset : BOOL
VAR_INPUT
    hSocket : RTS_IEC_HANDLE;
END_VAR
VAR_IN_OUT
    pfs : SOCKET_FD_SET;
END_VAR
    SysSockFdIsset := SysSocket.SysSockFdIsset(hSocket, pfs);
END_FUNCTION

(* Reads a dotted address into the number, in network byte order, that SOCKADDRESS holds. *)
FUNCTION SysSockInetAddr : RTS_IEC_RESULT
VAR_INPUT
    szIPAddress : STRING[255];
    pInAddr : POINTER TO UDINT;
END_VAR
    SysSockInetAddr := SysSocket.SysSockInetAddr(szIPAddress, pInAddr);
END_FUNCTION

(* Writes an address as dotted text into a variable of at least 16 bytes, its final 0 among them.
   *)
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
    SysSockInetNtoa := SysSocket.SysSockInetNtoa(pInAddr, szIPADDR, diIPAddrSize);
END_FUNCTION

(* The byte order of the network, big-endian, from the target's, little-endian on every target of
   truST, and back. *)
FUNCTION SysSockHtons : WORD
VAR_INPUT
    usHost : WORD;
END_VAR
    SysSockHtons := SysSocket.SysSockHtons(usHost);
END_FUNCTION

(* A 16-bit number that arrived in network byte order, in the byte order of this device. *)
FUNCTION SysSockNtohs : WORD
VAR_INPUT
    usNet : WORD;
END_VAR
    SysSockNtohs := SysSocket.SysSockNtohs(usNet);
END_FUNCTION

(* A 32-bit number of this device in network byte order. *)
FUNCTION SysSockHtonl : UDINT
VAR_INPUT
    ulHost : UDINT;
END_VAR
    SysSockHtonl := SysSocket.SysSockHtonl(ulHost);
END_FUNCTION

(* A 32-bit number that arrived in network byte order, in the byte order of this device. *)
FUNCTION SysSockNtohl : UDINT
VAR_INPUT
    ulNet : UDINT;
END_VAR
    SysSockNtohl := SysSocket.SysSockNtohl(ulNet);
END_FUNCTION
