(* CODESYS's SysSocket library on truST's socket blocks (specification 49 §14): the types and
   constants of CODESYS's libraries with CODESYS's members, types and values (SysSocket Interfaces,
   SysTypes2 Interfaces, CmpErrors2 Interfaces), each in the namespace that its library has there.
   short_names.st gives them, and the calls, the names without a namespace. *)
NAMESPACE SysTypes

(* A socket. CODESYS declares the handle as a pointer, and RTS_INVALID_HANDLE as -1, which a pointer
   of truST's cannot hold; here it is NULL (§14 item 3). *)
TYPE RTS_IEC_HANDLE : POINTER TO BYTE; END_TYPE

TYPE RTS_IEC_RESULT : UDINT; END_TYPE

VAR_GLOBAL CONSTANT
    RTS_INVALID_HANDLE : RTS_IEC_HANDLE := 0;
END_VAR

END_NAMESPACE

NAMESPACE SysSocket

(* The four bytes of an IPv4 address, first byte of the dotted text first. *)
TYPE UDINT_IN_BYTES :
STRUCT
    s_b1 : BYTE;
    s_b2 : BYTE;
    s_b3 : BYTE;
    s_b4 : BYTE;
END_STRUCT
END_TYPE

TYPE UDINT_IN_WORDS :
STRUCT
    s_w1 : WORD;
    s_w2 : WORD;
END_STRUCT
END_TYPE

(* An IPv4 address, as bytes, as words or as one number in network byte order: the three share
   their four bytes, as CODESYS's union does. *)
TYPE INADDR :
STRUCT OVERLAP
    S_un_b AT %B0 : UDINT_IN_BYTES;
    S_un_w AT %B0 : UDINT_IN_WORDS;
    ulAddr AT %B0 : UDINT;
END_STRUCT
END_TYPE

TYPE SOCKADDRESS :
STRUCT
    sin_family : INT;
    sin_port : UINT;
    sin_addr : INADDR;
    sin_zero : ARRAY[0..7] OF BYTE;
END_STRUCT
END_TYPE

(* What SysSockGetHostByName gives of a host: pAddrList points at a list of pointers to its addresses,
   each a number in network byte order, that a NULL ends (§14 item 11, D17): host.pAddrList[0]^ is the
   address. *)
TYPE SOCK_HOSTENT :
STRUCT
    szHostname : REFERENCE TO STRING[80];
    pAliasList : POINTER TO POINTER TO STRING;
    iHostAddrType : INT;
    iLengthAddr : INT;
    pAddrList : POINTER TO POINTER TO UDINT;
END_STRUCT
END_TYPE

(* The handles of the sockets that SysSockSelect watches. *)
TYPE SOCKET_FD_SET :
STRUCT
    fd_count : UDINT;
    fd_array : ARRAY[0..63] OF RTS_IEC_HANDLE;
END_STRUCT
END_TYPE

TYPE SOCKET_TIMEVAL :
STRUCT
    tv_sec : DINT;
    tv_usec : DINT;
END_STRUCT
END_TYPE

VAR_GLOBAL CONSTANT
    SOCKET_AF_INET : INT := 2;

    SOCKET_STREAM : DINT := 1;
    SOCKET_DGRAM : DINT := 2;
    SOCKET_RAW : DINT := 3;

    SOCKET_IPPROTO_IP : DINT := 0;
    SOCKET_IPPROTO_TCP : DINT := 6;
    SOCKET_IPPROTO_UDP : DINT := 17;

    SOCKET_SOL : DINT := 16#FFFF;
    SOCKET_SO_REUSEADDR : DINT := 16#4;
    SOCKET_SO_KEEPALIVE : DINT := 16#8;
    SOCKET_SO_BROADCAST : DINT := 16#20;
    SOCKET_SO_LINGER : DINT := 16#80;
    SOCKET_SO_REUSEPORT : DINT := 16#200;
    SOCKET_SO_SNDBUF : DINT := 16#1001;
    SOCKET_SO_RCVBUF : DINT := 16#1002;
    SOCKET_SO_SNDTIMEO : DINT := 16#1005;
    SOCKET_SO_RCVTIMEO : DINT := 16#1006;
    SOCKET_SO_ERROR : DINT := 16#1007;
    SOCKET_SO_TYPE : DINT := 16#1008;
    SOCKET_TCP_NODELAY : DINT := 1;

    SOCKET_INADDR_ANY : UDINT := 16#0;
    SOCKET_INADDR_LOOPBACK : UDINT := 16#7F000001;
    SOCKET_INADDR_BROADCAST : UDINT := 16#FFFFFFFF;
    SOCKET_INADDR_NONE : UDINT := 16#FFFFFFFF;

    SOCKET_MSG_NONE : DINT := 0;
    SOCKET_MSG_OOB : DINT := 1;
    SOCKET_MSG_PEEK : DINT := 2;
    SOCKET_MSG_DONTROUTE : DINT := 4;
    SOCKET_MSG_DONTWAIT : DINT := 8;

    SOCKET_FIONREAD : DINT := 1;
    SOCKET_FIONBIO : DINT := 2;

    SOCKET_SD_RECEIVE : DINT := 0;
    SOCKET_SD_SEND : DINT := 1;
    SOCKET_SD_BOTH : DINT := 2;

    SOCKET_FD_SETSIZE : DINT := 64;
END_VAR

END_NAMESPACE

(* The result codes of CmpErrors2's list Errors, named as CODESYS names them, Errors.ERR_OK. *)
NAMESPACE CmpErrors
NAMESPACE Errors
{attribute 'qualified_only'}
VAR_GLOBAL CONSTANT
    ERR_OK : UDINT := 16#0;
    ERR_FAILED : UDINT := 16#1;
    ERR_PARAMETER : UDINT := 16#2;
    ERR_TIMEOUT : UDINT := 16#5;
    ERR_NOBUFFER : UDINT := 16#6;
    ERR_NOTIMPLEMENTED : UDINT := 16#C;
    ERR_INVALID_HANDLE : UDINT := 16#14;
    ERR_NOT_SUPPORTED : UDINT := 16#18;
    ERR_SECURITY_CHECKS_FAILED : UDINT := 16#39;
    ERR_SOCK_NOTINITIALIZED : UDINT := 16#201;
    ERR_SOCK_NOTSOCKET : UDINT := 16#202;
    ERR_SOCK_AFUNSUPPORTED : UDINT := 16#203;
    ERR_SOCK_PROTOUNSUPPORTED : UDINT := 16#204;
    ERR_SOCK_NOBUFFER : UDINT := 16#205;
    ERR_SOCK_WOULDBLOCK : UDINT := 16#206;
    ERR_SOCK_ADDRINUSE : UDINT := 16#207;
    ERR_SOCK_ADDRNOTAVAILABLE : UDINT := 16#208;
    ERR_SOCK_CONNREFUSED : UDINT := 16#209;
    ERR_SOCK_TIMEDOUT : UDINT := 16#20A;
    ERR_SOCK_HOSTNOTFOUND : UDINT := 16#20B;
    ERR_SOCK_HOSTUNREACHABLE : UDINT := 16#20C;
    ERR_SOCK_ISCONNECTED : UDINT := 16#20D;
    ERR_SOCK_NOTCONNECTED : UDINT := 16#20E;
    ERR_SOCK_SHUTDOWN : UDINT := 16#20F;
    ERR_SOCK_MSGSIZE : UDINT := 16#210;
    ERR_SOCK_CLOSED : UDINT := 16#211;
END_VAR
END_NAMESPACE
END_NAMESPACE
