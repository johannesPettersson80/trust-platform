(* A client written as CODESYS programs write one: a function block whose methods make the SysSock
   calls with variables of their own, the library's namespace before each name, and the notation of
   CODESYS projects. It asks a server for the value of one register: it sends a header, a structure,
   and the register's name behind it, in one scan; the answer is a text behind its length, the high
   byte first. Once it has the answer it says goodbye and closes in the same scan. *)
TYPE ST_Header :
STRUCT
    byKind : BYTE;
    byLength : BYTE;
    uiNumber : UINT;
END_STRUCT
END_TYPE

TYPE E_Step :
(
    Idle := 0,
    Connecting := 1,
    Waiting := 2,
    Finished := 3,
    Failed := 4
);
END_TYPE

FUNCTION_BLOCK FB_RegisterClient
VAR_INPUT
    sHost : STRING(80);
    uiPort : UINT;
    sRegister : STRING(40);
END_VAR
VAR_OUTPUT
    eStep : E_Step;
    sAnswer : STRING(80);
    uiAnswerLength : UINT;
    udiLastResult : UDINT;
    xiLeft : __XINT;
END_VAR
VAR
    hSocket : SysTypes.RTS_IEC_HANDLE := SysTypes.RTS_INVALID_HANDLE;
    abyReceived : ARRAY[0..255] OF BYTE;
END_VAR
CASE eStep OF
    E_Step.Idle:
        IF Open() THEN
            eStep := E_Step.Connecting;
        ELSE
            eStep := E_Step.Failed;
        END_IF

    E_Step.Connecting:
        CASE Connect(sTo := sHost, uiTo := uiPort) OF
            CmpErrors.Errors.ERR_OK:
                IF Ask(sRegister) THEN
                    eStep := E_Step.Waiting;
                ELSE
                    eStep := E_Step.Failed;
                END_IF
            CmpErrors.Errors.ERR_SOCK_WOULDBLOCK:
                ;
        ELSE
            Close();
            eStep := E_Step.Failed;
        END_CASE

    E_Step.Waiting:
        IF TakeAnswer() THEN
            Say(16#7F, '');
            Close();
            eStep := E_Step.Finished;
        END_IF
END_CASE

METHOD PRIVATE Open : BOOL
VAR
    udiResult : SysTypes.RTS_IEC_RESULT;
    diNonBlocking : DINT := 1;
END_VAR
hSocket := SysSocket.SysSockCreate(SysSocket.SOCKET_AF_INET, SysSocket.SOCKET_STREAM, SysSocket.SOCKET_IPPROTO_TCP, ADR(udiResult));
IF hSocket = SysTypes.RTS_INVALID_HANDLE THEN
    udiLastResult := udiResult;
    RETURN;
END_IF
udiLastResult := SysSocket.SysSockIoctl(hSocket, SysSocket.SOCKET_FIONBIO, ADR(diNonBlocking));
Open := udiLastResult = CmpErrors.Errors.ERR_OK;
END_METHOD

METHOD PRIVATE Connect : SysTypes.RTS_IEC_RESULT
VAR_INPUT
    sTo : STRING(80);
    uiTo : UINT;
END_VAR
VAR
    stAddress : SysSocket.SOCKADDRESS;
    stHost : SysSocket.SOCK_HOSTENT;
    pudiAddress : POINTER TO UDINT;
END_VAR
stAddress.sin_family := SysSocket.SOCKET_AF_INET;
stAddress.sin_port := SysSocket.SysSockHtons(uiTo);
IF SysSocket.SysSockInetAddr(sTo, ADR(stAddress.sin_addr.ulAddr)) <> CmpErrors.Errors.ERR_OK THEN
    Connect := SysSocket.SysSockGetHostByName(sTo, ADR(stHost));
    IF Connect <> CmpErrors.Errors.ERR_OK THEN
        udiLastResult := Connect;
        RETURN;
    END_IF
    pudiAddress := stHost.pAddrList[0];
    stAddress.sin_addr.ulAddr := pudiAddress^;
END_IF
Connect := SysSocket.SysSockConnect(hSocket, ADR(stAddress), SIZEOF(stAddress));
udiLastResult := Connect;
END_METHOD

(* Two sends in one scan: the header and the name. *)
METHOD PRIVATE Ask : BOOL
VAR_INPUT
    sName : STRING(40);
END_VAR
Ask := Say(16#31, sName);
END_METHOD

METHOD PRIVATE Say : BOOL
VAR_INPUT
    byKind : BYTE;
    sText : STRING(40);
END_VAR
VAR
    stHeader : ST_Header;
    udiResult : SysTypes.RTS_IEC_RESULT;
    xiSent : __XINT;
    xiLength : __XINT;
END_VAR
xiLength := LEN(sText);
stHeader.byKind := byKind;
stHeader.byLength := __XINT_TO_BYTE(xiLength);
stHeader.uiNumber := SysSocket.SysSockHtons(16#0102);
xiSent := SysSocket.SysSockSend(hSocket, ADR(stHeader), SIZEOF(stHeader), 0, ADR(udiResult));
Say := xiSent = SIZEOF(stHeader) AND udiResult = CmpErrors.Errors.ERR_OK;
IF Say AND xiLength > 0 THEN
    xiSent := SysSocket.SysSockSend(hSocket, ADR(sText), xiLength, 0, ADR(udiResult));
    Say := xiSent = xiLength AND udiResult = CmpErrors.Errors.ERR_OK;
END_IF
udiLastResult := udiResult;
END_METHOD

METHOD PRIVATE TakeAnswer : BOOL
VAR
    udiResult : SysTypes.RTS_IEC_RESULT;
    xiReceived : __XINT;
    pbyAnswer : POINTER TO BYTE;
    uiIndex : UINT;
END_VAR
xiReceived := SysSocket.SysSockRecv(hSocket, ADR(abyReceived), SIZEOF(abyReceived), 0, ADR(udiResult));
udiLastResult := udiResult;
IF xiReceived <= 2 THEN
    RETURN;
END_IF
uiAnswerLength := SHL(BYTE_TO_UINT(abyReceived[0]), 8) OR BYTE_TO_UINT(abyReceived[1]);
pbyAnswer := ADR(sAnswer);
FOR uiIndex := 1 TO uiAnswerLength DO
    pbyAnswer[uiIndex - 1] := abyReceived[uiIndex + 1];
END_FOR
pbyAnswer[uiAnswerLength] := 0;
xiLeft := xiReceived - uiAnswerLength - 2;
TakeAnswer := TRUE;
END_METHOD

METHOD PRIVATE Close : BOOL
IF hSocket <> SysTypes.RTS_INVALID_HANDLE THEN
    SysSocket.SysSockClose(hSocket);
    hSocket := SysTypes.RTS_INVALID_HANDLE;
    Close := TRUE;
END_IF
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    fbClient : FB_RegisterClient;
    sHost : STRING(80);
    uiPort : UINT;
END_VAR
IF uiPort <> 0 THEN
    fbClient(sHost := sHost, uiPort := uiPort, sRegister := 'speed');
END_IF
END_PROGRAM
