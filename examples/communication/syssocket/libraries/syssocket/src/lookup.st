(* The names that SysSockGetHostByName looked up (specification 49 §14 item 4, item 11 D16): the call
   never waits for a name server, so it gives a name an address that stands for it, of 240.0.0.0/8,
   which no network uses, and SysSockConnect and SysSockSendTo give the block the name back. The
   runtime then resolves it, under the rules of [runtime.sockets] for names (§3 item 2). *)
NAMESPACE SysSocket

VAR_GLOBAL CONSTANT
    (* The first number of an address that stands for a name. *)
    StandIn : BYTE := 240;
    (* The addresses that stand for names, 240.0.0.1 to 240.255.255.255. *)
    StandInCount : UDINT := 16777215;
END_VAR

(* A name that the layer keeps, with its address and the list that SOCK_HOSTENT points at. *)
TYPE KnownName :
STRUCT
    Name : STRING[80];
    Addr : INADDR;
    (* Addr stands for the name; an address of four numbers has its own. *)
    StandsFor : BOOL;
    (* The address's pointer, and the NULL that ends the list. *)
    List : ARRAY[0..1] OF POINTER TO UDINT;
    (* Its last lookup, counted over all names. *)
    LastUse : ULINT;
    (* A connect could not resolve it, and no lookup has said so yet. *)
    Unknown : BOOL;
END_STRUCT
END_TYPE

VAR_GLOBAL
    Names : ARRAY[1..NameCount] OF KnownName;
    (* The end of the list of a host's other names, of which there are none. *)
    NoAliases : ARRAY[0..0] OF POINTER TO STRING;
    Lookups : ULINT;
    (* The last address given that stands for a name, as its place among them. *)
    LastStandIn : UDINT;
END_VAR

(* The place of a name among those that the layer keeps: the one it has, or that of the name looked
   up longest ago, which it takes. An address of four numbers is its own address. *)
FUNCTION KeepName : INT
VAR_INPUT
    name : STRING[80];
END_VAR
VAR
    i : INT;
    own : INADDR;
END_VAR
    KeepName := 1;
    FOR i := 1 TO NameCount DO
        IF Names[i].Name = name THEN
            KeepName := i;
            EXIT;
        END_IF;
        IF Names[i].LastUse < Names[KeepName].LastUse THEN
            KeepName := i;
        END_IF;
    END_FOR;
    Lookups := Lookups + 1;
    Names[KeepName].LastUse := Lookups;
    IF Names[KeepName].Name = name THEN
        RETURN;
    END_IF;
    Names[KeepName].StandsFor := NOT ParseAddress(name, own);
    IF Names[KeepName].StandsFor THEN
        (* The next address that stands for no name the layer keeps. *)
        REPEAT
            LastStandIn := LastStandIn MOD StandInCount + 1;
            own.ulAddr := SysSockHtonl(SHL(BYTE_TO_UDINT(StandIn), 24) + LastStandIn);
        UNTIL NameOf(own) = 0
        END_REPEAT;
    END_IF;
    Names[KeepName].Name := name;
    Names[KeepName].Addr := own;
    Names[KeepName].List[0] := ADR(Names[KeepName].Addr.ulAddr);
    Names[KeepName].List[1] := 0;
    Names[KeepName].Unknown := FALSE;
END_FUNCTION

(* The place of the name that an address stands for; 0 for an address that stands for none. *)
FUNCTION NameOf : INT
VAR_INPUT
    addr : INADDR;
END_VAR
VAR
    i : INT;
END_VAR
    NameOf := 0;
    IF addr.S_un_b.s_b1 <> StandIn THEN
        RETURN;
    END_IF;
    FOR i := 1 TO NameCount DO
        IF Names[i].StandsFor AND Names[i].Addr.ulAddr = addr.ulAddr THEN
            NameOf := i;
            RETURN;
        END_IF;
    END_FOR;
END_FUNCTION

(* What a block's Host or RemoteHost takes for an address: the name that it stands for, or its own
   text. FALSE for an address of 240.0.0.0/8 that stands for no name the layer keeps. *)
FUNCTION HostText : BOOL
VAR_INPUT
    addr : INADDR;
END_VAR
VAR_IN_OUT
    host : STRING[80];
END_VAR
VAR
    i : INT;
END_VAR
    HostText := TRUE;
    i := NameOf(addr);
    IF i <> 0 THEN
        host := Names[i].Name;
    ELSIF addr.S_un_b.s_b1 = StandIn THEN
        HostText := FALSE;
    ELSE
        host := AddrText(addr);
    END_IF;
END_FUNCTION

(* Notes that a connect could not resolve a name: the name's next lookup says so, while the layer
   keeps the name (§14 item 4). *)
FUNCTION NoteUnknown : BOOL
VAR_INPUT
    name : STRING[80];
END_VAR
VAR
    i : INT;
END_VAR
    NoteUnknown := FALSE;
    FOR i := 1 TO NameCount DO
        IF Names[i].Name = name THEN
            Names[i].Unknown := TRUE;
            NoteUnknown := TRUE;
            RETURN;
        END_IF;
    END_FOR;
END_FUNCTION

(* Gives the address of a host by its name, without waiting for a name server (§14 item 11, D16): an
   address of four numbers gives itself, and a name the address that stands for it. After a connect
   that could not resolve the name, the first lookup answers ERR_SOCK_HOSTNOTFOUND, and the next one
   gives the address again. *)
FUNCTION SysSockGetHostByName : RTS_IEC_RESULT
VAR_INPUT
    szHostName : STRING[255];
    pHost : POINTER TO SOCK_HOSTENT;
END_VAR
VAR
    i : INT;
END_VAR
    IF pHost = 0 OR LEN(szHostName) > 80 THEN
        SysSockGetHostByName := Errors.ERR_PARAMETER;
        RETURN;
    END_IF;
    IF LEN(szHostName) = 0 THEN
        SysSockGetHostByName := Errors.ERR_SOCK_HOSTNOTFOUND;
        RETURN;
    END_IF;
    i := KeepName(szHostName);
    IF Names[i].Unknown THEN
        Names[i].Unknown := FALSE;
        SysSockGetHostByName := Errors.ERR_SOCK_HOSTNOTFOUND;
        RETURN;
    END_IF;
    pHost^.szHostname REF= Names[i].Name;
    pHost^.pAliasList := ADR(NoAliases[0]);
    pHost^.iHostAddrType := SOCKET_AF_INET;
    pHost^.iLengthAddr := 4;
    pHost^.pAddrList := ADR(Names[i].List[0]);
    SysSockGetHostByName := Errors.ERR_OK;
END_FUNCTION

END_NAMESPACE
