//! The words on the buttons (specification 25 §5, rule 6). The same button has the same words wherever it
//! stands, and none of them holds a name, a number or an address: the text beside a button says what
//! it is about. The other text modules take their labels from here, and `tests::buttons` refuses a
//! button with any other word.

pub const ADD: &str = "Add";
pub const ADD_ANYWAY: &str = "Add anyway";
pub const ADD_DEVICE: &str = "Add device";
pub const ADD_RUNTIME: &str = "Add runtime";
pub const ALLOW: &str = "Allow";
pub const ALLOW_ALL_VARIABLES: &str = "Allow all variables";
pub const CANCEL: &str = "Cancel";
pub const CHOOSE_CHANNELS: &str = "Choose channels";
pub const CHOOSE_VARIABLES: &str = "Choose variables";
pub const CLOSE: &str = "Close";
pub const COLD_RESTART: &str = "Cold restart";
pub const COMPARE: &str = "Compare with project";
pub const CONNECT: &str = "Connect";
pub const CONTINUE: &str = "Continue";
pub const CONTINUE_WITHOUT_ENCRYPTION: &str = "Continue without encryption";
pub const CONTROL_STUDIO: &str = "Open in Control Studio";
/// The entry goes into `StaticRoutes.xml` of the `TwinCAT` controller.
pub const COPY_ROUTE_ENTRY: &str = "Copy the route entry";
/// The script runs in `PowerShell` on the `TwinCAT` controller.
pub const COPY_SCRIPT: &str = "Copy the script";
pub const CREATE_PROJECT: &str = "Create project";
pub const CREATE_ROUTE: &str = "Create route";
pub const DEBUG: &str = "Debug";
pub const DISCONNECT: &str = "Disconnect";
pub const DOWNLOAD: &str = "Download";
pub const END_DEBUG: &str = "End Debug";
pub const ENTER_ADDRESS: &str = "Enter address";
pub const ENTER_TOKEN: &str = "Enter token";
pub const HIDE_COMPARISON: &str = "Hide comparison";
pub const IDENTIFY: &str = "Identify";
pub const IGNORE: &str = "Ignore in this project";
pub const INSTALL_TRUST: &str = "Install truST";
pub const LIVE_VALUES: &str = "Live Values";
pub const LOAD_SAVED: &str = "Load the saved values";
/// The settings that a chip keeps itself.
pub const NETWORK_AND_NAME: &str = "Network and name";
pub const NOT_NOW: &str = "Not now";
pub const ONLINE_CHANGE: &str = "Online Change";
pub const OPEN_FILE: &str = "Open file";
pub const OPEN_FOLDER: &str = "Open folder";
pub const OPEN_GUIDE: &str = "Open the guide";
pub const OPEN_PROGRAM: &str = "Open program";
pub const OPTIONS: &str = "Options";
pub const READ: &str = "Read";
pub const READ_AGAIN: &str = "Read again";
pub const REMOVE: &str = "Remove";
pub const REMOVE_FROM_CANVAS: &str = "Remove from the canvas";
pub const REMOVE_FROM_PROJECT: &str = "Remove from the project";
pub const RESTART: &str = "Restart";
pub const RESUME: &str = "Resume";
pub const SAVE: &str = "Save";
pub const SAVE_AND_RESTART: &str = "Save and restart";
pub const SAVE_CERTIFICATE: &str = "Save the certificate";
pub const SEARCH: &str = "Search";
pub const SEARCH_AGAIN: &str = "Search again";
pub const SEARCH_FOR_DEVICES: &str = "Search for devices";
pub const SET_AS_RUN_TARGET: &str = "Set as run target";
pub const SETTINGS: &str = "Settings";
pub const SHOW: &str = "Show";
pub const SHOW_ALL: &str = "Show all";
pub const SHOW_IGNORED: &str = "Show what this project ignores";
pub const SHOW_IN_PROGRAM: &str = "Show in the program";
pub const SHOW_LOG: &str = "Show log";
pub const SHOW_PROBLEMS: &str = "Show problems";
pub const SIGN_IN: &str = "Sign in";
pub const START: &str = "Start";
pub const STOP: &str = "Stop";
pub const STOP_IGNORING: &str = "Stop ignoring";
pub const TEST: &str = "Test";
pub const TRUST_RUNTIME: &str = "Trust this runtime";
pub const TRUST_SERVER: &str = "Trust this server";
pub const TRY_AGAIN: &str = "Try again";
pub const TURN_OFF: &str = "Turn off";
pub const TURN_OFF_ALL: &str = "Turn off all";
pub const TURN_ON: &str = "Turn on";
pub const TURN_ON_ALL: &str = "Turn on all";
pub const UNDO: &str = "Undo";
pub const UPDATE_TRUST: &str = "Update truST";
pub const USE_FREE_PORT: &str = "Use a free port";
pub const WARM_RESTART: &str = "Warm restart";

/// Every word that a button may have.
pub const ALL: &[&str] = &[
    ADD,
    ADD_ANYWAY,
    ADD_DEVICE,
    ADD_RUNTIME,
    ALLOW,
    ALLOW_ALL_VARIABLES,
    CANCEL,
    CHOOSE_CHANNELS,
    CHOOSE_VARIABLES,
    CLOSE,
    COLD_RESTART,
    COMPARE,
    CONNECT,
    CONTINUE,
    CONTINUE_WITHOUT_ENCRYPTION,
    CONTROL_STUDIO,
    COPY_ROUTE_ENTRY,
    COPY_SCRIPT,
    CREATE_PROJECT,
    CREATE_ROUTE,
    DEBUG,
    DISCONNECT,
    DOWNLOAD,
    END_DEBUG,
    ENTER_ADDRESS,
    ENTER_TOKEN,
    HIDE_COMPARISON,
    IDENTIFY,
    IGNORE,
    INSTALL_TRUST,
    LIVE_VALUES,
    LOAD_SAVED,
    NETWORK_AND_NAME,
    NOT_NOW,
    ONLINE_CHANGE,
    OPEN_FILE,
    OPEN_FOLDER,
    OPEN_GUIDE,
    OPEN_PROGRAM,
    OPTIONS,
    READ,
    READ_AGAIN,
    REMOVE,
    REMOVE_FROM_CANVAS,
    REMOVE_FROM_PROJECT,
    RESTART,
    RESUME,
    SAVE,
    SAVE_AND_RESTART,
    SAVE_CERTIFICATE,
    SEARCH,
    SEARCH_AGAIN,
    SEARCH_FOR_DEVICES,
    SET_AS_RUN_TARGET,
    SETTINGS,
    SHOW,
    SHOW_ALL,
    SHOW_IGNORED,
    SHOW_IN_PROGRAM,
    SHOW_LOG,
    SHOW_PROBLEMS,
    SIGN_IN,
    START,
    STOP,
    STOP_IGNORING,
    TEST,
    TRUST_RUNTIME,
    TRUST_SERVER,
    TRY_AGAIN,
    TURN_OFF,
    TURN_OFF_ALL,
    TURN_ON,
    TURN_ON_ALL,
    UNDO,
    UPDATE_TRUST,
    USE_FREE_PORT,
    WARM_RESTART,
];
