(* Socket addresses as the blocks take them and CODESYS's SOCKADDRESS holds them (specification 49
   §14 item 4): the dotted text of a block's Host and FromHost, and the bytes and the port in network
   byte order of a program's address. *)
NAMESPACE SysSocket

(* A byte as decimal text. *)
FUNCTION Octet : STRING[3]
VAR_INPUT
    b : BYTE;
END_VAR
    Octet := UDINT_TO_STRING(BYTE_TO_UDINT(b));
END_FUNCTION

(* The dotted text of an address. *)
FUNCTION DottedText : STRING[15]
VAR_INPUT
    addr : INADDR;
END_VAR
    DottedText := CONCAT(CONCAT(CONCAT(CONCAT(CONCAT(CONCAT(Octet(addr.S_un_b.s_b1), '.'),
        Octet(addr.S_un_b.s_b2)), '.'), Octet(addr.S_un_b.s_b3)), '.'), Octet(addr.S_un_b.s_b4));
END_FUNCTION

(* The text a block's Host or LocalHost takes: empty for 0.0.0.0, which is every interface. *)
FUNCTION AddrText : STRING[80]
VAR_INPUT
    addr : INADDR;
END_VAR
    IF addr.ulAddr = 0 THEN
        AddrText := '';
    ELSE
        AddrText := DottedText(addr);
    END_IF;
END_FUNCTION

(* Reads the four numbers of a dotted address into the bytes of addr. FALSE for any other text. *)
FUNCTION ParseAddress : BOOL
VAR_INPUT
    text : STRING[255];
END_VAR
VAR_IN_OUT
    addr : INADDR;
END_VAR
VAR
    i : INT;
    n : INT;
    pos : INT;
    ch : STRING[1];
    value : DINT;
    digits : INT;
    found : ARRAY[1..4] OF DINT;
END_VAR
    ParseAddress := FALSE;
    n := 1;
    value := 0;
    digits := 0;
    FOR i := 1 TO LEN(text) DO
        ch := MID(text, 1, i);
        (* The place of the character among the digits, 1 for '0' up to 10 for '9'; 0 for any other. *)
        pos := FIND('0123456789', ch);
        IF pos > 0 THEN
            value := value * 10 + (pos - 1);
            digits := digits + 1;
            IF digits > 3 OR value > 255 THEN
                RETURN;
            END_IF;
        ELSIF ch = '.' AND digits > 0 AND n < 4 THEN
            found[n] := value;
            n := n + 1;
            value := 0;
            digits := 0;
        ELSE
            RETURN;
        END_IF;
    END_FOR;
    IF n <> 4 OR digits = 0 THEN
        RETURN;
    END_IF;
    found[4] := value;
    addr.S_un_b.s_b1 := DINT_TO_BYTE(found[1]);
    addr.S_un_b.s_b2 := DINT_TO_BYTE(found[2]);
    addr.S_un_b.s_b3 := DINT_TO_BYTE(found[3]);
    addr.S_un_b.s_b4 := DINT_TO_BYTE(found[4]);
    ParseAddress := TRUE;
END_FUNCTION

(* A port as the program's address holds it, in network byte order, and back. *)
FUNCTION NetPort : UINT
VAR_INPUT
    port : UINT;
END_VAR
    NetPort := WORD_TO_UINT(SysSockHtons(UINT_TO_WORD(port)));
END_FUNCTION

FUNCTION HostPort : UINT
VAR_INPUT
    port : UINT;
END_VAR
    HostPort := WORD_TO_UINT(SysSockNtohs(UINT_TO_WORD(port)));
END_FUNCTION

(* Writes an address and a port into the program's SOCKADDRESS and its size. *)
FUNCTION FillNumber : BOOL
VAR_INPUT
    addr : INADDR;
    port : UINT;
    pSockAddr : POINTER TO SOCKADDRESS;
    pdiSockAddrSize : POINTER TO DINT;
END_VAR
    FillNumber := FALSE;
    IF pSockAddr = 0 THEN
        RETURN;
    END_IF;
    pSockAddr^.sin_family := SOCKET_AF_INET;
    pSockAddr^.sin_port := NetPort(port);
    pSockAddr^.sin_addr := addr;
    IF pdiSockAddrSize <> 0 THEN
        pdiSockAddrSize^ := AddressSize;
    END_IF;
    FillNumber := TRUE;
END_FUNCTION

(* Writes the address a block gives, host and port, into the program's SOCKADDRESS and its size. *)
FUNCTION FillAddress : BOOL
VAR_INPUT
    host : STRING[80];
    port : UINT;
    pSockAddr : POINTER TO SOCKADDRESS;
    pdiSockAddrSize : POINTER TO DINT;
END_VAR
VAR
    addr : INADDR;
END_VAR
    ParseAddress(host, addr);
    FillAddress := FillNumber(addr, port, pSockAddr, pdiSockAddrSize);
END_FUNCTION

END_NAMESPACE
