//! The settings of the project itself: its sources, its build, the editor, the display and what truST
//! keeps of the canvas.

use super::{group, more, row, Choice, Group, Row, ON};

const LSP: &str = "trust-lsp.toml";
const RUST: &str = "trust.toml";
const SCREEN: &str = "hmi/screen.toml";
const DEVICES: &str = ".trust-runtime/devices.toml";

/// Settings that truST only passes on to other tools.
const FOR_OTHERS: &str = "truST does not use it: it only tells it to other tools that ask.";

pub(super) const GROUPS: &[Group] = &[
    group(
        LSP,
        "project",
        &[
            row(
                "include_paths",
                "Program folders",
                "The folders of your program. With none, it is the whole project folder.",
            ),
            row(
                "library_paths",
                "Library folders",
                "Folders with blocks that the editor should know.",
            ),
            row(
                "vendor_profile",
                "Write like",
                "The PLC whose rules and style the editor follows.",
            )
            .choices(&[
                ("iec", "The IEC standard", ""),
                ("codesys", "CODESYS", ""),
                ("beckhoff", "Beckhoff TwinCAT", ""),
                ("twincat", "Beckhoff TwinCAT", ""),
                ("siemens", "Siemens", ""),
                ("mitsubishi", "Mitsubishi GX Works3", ""),
                ("gxworks3", "Mitsubishi GX Works3", ""),
            ]),
            row(
                "stdlib",
                "Standard blocks",
                "What the editor suggests: full, iec, none, or names such as TON.",
            ),
        ],
    ),
    group(
        LSP,
        "libraries",
        &[
            row(
                "",
                "Editor libraries",
                "Folders with blocks that the editor should know, with a name and a manual.",
            ),
            row("*.name", "Name", "What the library is called."),
            row("*.path", "Folder", "It starts in the project's folder."),
            row(
                "*.docs",
                "Manuals",
                "Markdown files. The editor shows their text beside the blocks.",
            ),
            more(
                "*.version",
                "Version",
                "Other libraries can ask for this version.",
            ),
            more(
                "*.dependencies",
                "Needs",
                "The other libraries that this one uses.",
            ),
            row(
                "*.dependencies.*.name",
                "Name",
                "The library that it needs.",
            ),
            row(
                "*.dependencies.*.version",
                "Version",
                "Only this version will do. Empty takes any.",
            ),
        ],
    ),
    group(
        LSP,
        "dependencies",
        &[
            row(
                "",
                "Libraries",
                "The truST libraries that the program uses, from a folder or from Git.",
            ),
            row(
                "*.path",
                "Folder",
                "Where it is, seen from the project's folder.",
            ),
            row(
                "*.git",
                "Git address",
                "Where it is, when it does not come from a folder.",
            ),
            row(
                "*.version",
                "Version",
                "Only this version will do. Empty takes any.",
            ),
            more("*.tag", "Git tag", "Takes the state with this tag."),
            more("*.branch", "Git branch", "Takes the newest state of it."),
            more("*.rev", "Git commit", "Takes exactly this state."),
        ],
    ),
    group(
        LSP,
        "package",
        &[more(
            "version",
            "Version of this project",
            "For projects that use this one as a library.",
        )],
    ),
    group(
        LSP,
        "dependency_policy",
        &[
            more(
                "allowed_git_hosts",
                "Allowed Git servers",
                "Libraries come only from these, such as github.com. With none, from all.",
            ),
            more(
                "allow_ssh",
                "Allow Git over SSH",
                "For addresses such as git@github.com.",
            ),
            more(
                "allow_http",
                "Allow Git without encryption",
                "Somebody on the network could then change the library on its way.",
            ),
        ],
    ),
    group(
        LSP,
        "native",
        &[more(
            "crate",
            "Rust code of this library",
            "The folder of its Cargo project. A program gets the code of the blocks that it uses.",
        )],
    ),
    group(
        LSP,
        "signing",
        &[more(
            "key",
            "Signing key",
            "The key file that signs your programs. Keep it secret.",
        )],
    ),
    group(
        LSP,
        "build",
        &[
            row(
                "debug",
                "For debugging",
                "A program that can be debugged runs a little slower.",
            ),
            row(
                "embed_source",
                "Take the sources along",
                "The runtime then knows the text of the program that it runs.",
            ),
            row(
                "dependencies_locked",
                "Only the noted libraries",
                "Refuses a library that is not the one in the lock file.",
            ),
            row(
                "dependencies_offline",
                "Stay off the network",
                "Uses only libraries that are already here.",
            ),
            more(
                "dependency_lockfile",
                "Lock file",
                "It notes the exact version of every library.",
            ),
            more("profile", "Profile", FOR_OTHERS),
            more("target", "Target", FOR_OTHERS),
            more("flags", "Flags", FOR_OTHERS),
            more("defines", "Definitions", FOR_OTHERS),
        ],
    ),
    group(
        LSP,
        "targets",
        &[
            more("", "Targets for other tools", FOR_OTHERS),
            row("*.name", "Name", "What the target is called."),
            row("*.profile", "Profile", FOR_OTHERS),
            row("*.flags", "Flags", FOR_OTHERS),
            row("*.defines", "Definitions", FOR_OTHERS),
        ],
    ),
    group(
        LSP,
        "diagnostics",
        &[
            row(
                "rule_pack",
                "Strictness",
                "A set of rules for safety programs. What you choose below still counts.",
            )
            .choices(&[
                (
                    "iec-safety",
                    "Safety",
                    "Every warning; the serious ones are errors.",
                ),
                ("codesys-safety", "Safety", ""),
                ("beckhoff-safety", "Safety", ""),
                ("twincat-safety", "Safety", ""),
                ("mitsubishi-safety", "Safety", ""),
                ("gxworks3-safety", "Safety", ""),
                (
                    "siemens-safety",
                    "Safety, as Siemens writes",
                    "A CASE without ELSE and a conversion that is not written are fine.",
                ),
            ]),
            row(
                "warn_unused",
                "Unused variables and blocks",
                "Warns when something is never used.",
            ),
            row(
                "warn_unreachable",
                "Code that never runs",
                "Warns about lines after a RETURN, for example.",
            ),
            row(
                "warn_shadowed",
                "Names that hide others",
                "Warns when a name hides the same name further out.",
            ),
            row(
                "warn_implicit_conversion",
                "Hidden conversions",
                "Warns when a type changes without a conversion in the text.",
            ),
            row(
                "warn_missing_else",
                "CASE without ELSE",
                "Warns, because a value can then do nothing.",
            ),
            row(
                "warn_numeric_hazards",
                "Risky arithmetic",
                "Warns when real numbers are compared with = and at a division by 0.",
            ),
            row(
                "warn_nondeterminism",
                "Time and direct addresses",
                "Warns about values that differ from run to run, such as the clock or %IX0.0.",
            ),
            row(
                "warn_deprecated",
                "Outdated blocks",
                "Warns when something should no longer be used.",
            ),
            row(
                "warn_complexity",
                "Blocks that are too complex",
                "Warns when a block has more than 15 ways through it.",
            ),
            more(
                "severity_overrides",
                "Your own choice for a rule",
                "The number of a rule, such as W003, and how it is shown.",
            ),
            row(
                "severity_overrides.*",
                "Shown as",
                "How the editor shows it.",
            )
            .choices(&[
                ("error", "An error", ""),
                ("warning", "A warning", ""),
                ("info", "Information", ""),
                ("hint", "A hint", ""),
            ]),
            more(
                "external_paths",
                "Messages of other tools",
                "JSON files whose messages the editor shows with its own.",
            ),
        ],
    ),
    group(
        LSP,
        "indexing",
        &[
            row(
                "cache",
                "Remember the files",
                "The editor then opens a large project faster.",
            ),
            more(
                "cache_dir",
                "Folder of the memory",
                "It starts in the project's folder.",
            )
            .when("cache", ON),
            more(
                "max_files",
                "Most files",
                "The editor reads the others when you open them. 0 is no limit.",
            ),
            more(
                "max_ms",
                "Longest reading",
                "The editor reads the rest when you open it. 0 is no limit.",
            ),
            more(
                "memory_budget_mb",
                "Memory for closed files",
                "When they need more, the editor forgets the ones used longest ago.",
            ),
            more(
                "evict_to_percent",
                "Forgets down to",
                "How much of that memory stays in use then.",
            ),
            more(
                "throttle_idle_ms",
                "Pause between files",
                "How long the editor rests after each file while you do nothing.",
            ),
            more(
                "throttle_active_ms",
                "Pause while you type",
                "How long the editor rests after each file while you work.",
            ),
            more(
                "throttle_max_ms",
                "Longest pause",
                "On a slow computer the pauses grow up to this.",
            ),
            more(
                "throttle_active_window_ms",
                "You work until",
                "So long after your last key the editor still counts you as working.",
            ),
        ],
    ),
    group(
        LSP,
        "workspace",
        &[
            more(
                "priority",
                "Order among projects",
                "The highest number is the main project of the window.",
            ),
            more(
                "visibility",
                "In the search for names",
                "Whether the search of the whole window finds this project's names.",
            )
            .choices(&[
                ("public", "Always", ""),
                ("private", "Only when you type a name", ""),
                ("hidden", "Never", ""),
            ]),
        ],
    ),
    group(
        LSP,
        "telemetry",
        &[
            more(
                "enabled",
                "Write a log of the editor",
                "Counts and times only, in a file of the project. Nothing is sent.",
            ),
            more(
                "path",
                "File of that log",
                "It starts in the project's folder.",
            )
            .when("enabled", ON),
            more(
                "flush_every",
                "Writes after",
                "So many requests of the editor.",
            )
            .when("enabled", ON),
        ],
    ),
    group(
        LSP,
        "runtime",
        &[
            row(
                "control_endpoint",
                "Runtime of the editor",
                "The runtime whose values the editor shows beside your text.",
            ),
            row(
                "control_auth_token",
                "Its access token",
                "The file keeps it as plain text, so keep it out of a public repository.",
            ),
        ],
    ),
    group(
        RUST,
        "rust",
        &[row(
            "crate",
            "Rust folder",
            "The folder of the project's Rust code, such as rust.",
        )],
    ),
    group(
        RUST,
        "timing",
        &[
            row(
                "profile",
                "When a block takes too long",
                "What the build does when Rust blocks need more time than their task has.",
            )
            .choices(&[
                ("development", "Warns", ""),
                ("production", "Refuses to build", ""),
            ]),
            more(
                "budgets",
                "Longest time of a block",
                "For each Rust block and each kind of computer, such as 40us.",
            ),
            more(
                "measured",
                "Measured times",
                "What truST measured on a device. You need not change it.",
            ),
            row(
                "measured.*.*.longest",
                "Longest call",
                "In billionths of a second.",
            ),
            row(
                "measured.*.*.device",
                "Device",
                "The device that it was measured on.",
            ),
            row(
                "measured.*.*.code",
                "Program",
                "The check sum of the program that was measured.",
            ),
        ],
    ),
    group(
        RUST,
        "services",
        &[
            row(
                "",
                "Services",
                "Programs of their own that work with the runtime, such as one for recipes.",
            ),
            row(
                "*.writes",
                "May write",
                "The variables that it may change, such as Recipe.target.",
            ),
            row(
                "*.heartbeat",
                "Sign of life every",
                "Such as 500ms. The program sees by it that the service runs.",
            ),
            row(
                "*.credentials",
                "File with its token",
                "Keep that file out of the repository.",
            ),
            more(
                "*.endpoint",
                "Runtime",
                "Empty is the runtime of this project.",
            ),
            more(
                "*.package",
                "Cargo package",
                "What is installed on the computer as this service.",
            ),
        ],
    ),
    group(
        RUST,
        "resource",
        &[row(
            "name",
            "Resource",
            "What the PLC of a program in Rust is called.",
        )],
    ),
    group(
        RUST,
        "tasks",
        &[
            row("", "Tasks", "When the programs in Rust run."),
            row("*.interval", "Runs every", "Such as 10ms."),
            row(
                "*.event",
                "Runs when",
                "The BOOL variable that starts it once, in place of a time.",
            ),
            row("*.priority", "Priority", "0 is the most urgent."),
        ],
    ),
    group(
        RUST,
        "programs",
        &[
            row("", "Programs", "The programs in Rust that run."),
            row("*.type", "Program", "Its name in the Rust code."),
            row("*.task", "Task", "The task that runs it."),
        ],
    ),
    group(
        RUST,
        "globals",
        &[
            row(
                "",
                "Global variables",
                "Those that the programs in Rust share.",
            ),
            row("*.type", "Type", "Such as REAL."),
            row(
                "*.init",
                "First value",
                "Empty is the usual one of the type.",
            ),
        ],
    ),
    group(
        RUST,
        "bindings",
        &[row(
            "",
            "Inputs and outputs",
            "A variable such as Pal1.part_present, and its address such as %IX0.0.",
        )],
    ),
    group(
        "fleet.toml",
        "runtime",
        &[
            row("", "Runtimes", "Those that truST starts and stops here."),
            row("*.name", "Name", "Letters, digits, - and _."),
            row(
                "*.path",
                "Project folder",
                "Where its program and its settings are.",
            ),
            row(
                "*.control_endpoint",
                "Reached at",
                "It must be the address under Control access of that runtime.",
            ),
            row(
                "*.web_port",
                "Port of its web pages",
                "It must be the port under Web and HMI of that runtime.",
            ),
        ],
    ),
    group(
        DEVICES,
        "computers",
        &[
            row(
                "",
                "Computers",
                "Those that you put on the canvas, in their order there.",
            ),
            row(
                "*.name",
                "Name",
                "What it is called on the canvas. Empty shows its address.",
            ),
            row(
                "*.address",
                "Address",
                "Its name or IP address in the network.",
            ),
            more(
                "*.runtimes",
                "Runtimes elsewhere",
                "Addresses of its runtimes that differ from its own, such as a forwarded port.",
            ),
        ],
    ),
    group(
        DEVICES,
        "runtimes",
        &[
            row(
                "",
                "Runtimes with this project",
                "Those elsewhere that this project is for. The devices that you add to one go into this project.",
            ),
            row("*.address", "Address", "Where the canvas reaches it."),
            more(
                "*.resource",
                "Name of its program",
                "What the program that it got from here calls its resource.",
            ),
            more(
                "*.program",
                "Checksum of its program",
                "The SHA-256 of that program. It shows whether the runtime still has it.",
            ),
            more(
                "*.devices",
                "Devices that came along",
                "A checksum of each device that the last download brought. It shows what a chip runs with, which \
                 does not say it itself.",
            ),
        ],
    ),
    group(
        DEVICES,
        "discover",
        &[
            row(
                "protocols",
                "Search for",
                "What the device search looks for. With none, everything harmless.",
            ),
            row("protocols.*", "Search for", "").choices(&[
                ("trust_runtime", "truST runtimes", ""),
                ("computer", "Computers", ""),
                ("ads", "Beckhoff TwinCAT", ""),
                ("modbus_tcp", "Modbus TCP", ""),
                ("mqtt", "MQTT", ""),
                ("opcua", "OPC UA", ""),
                ("ethercat", "EtherCAT", ""),
                ("gpio", "Pins", ""),
                ("serial", "Serial ports", ""),
                ("usb", "USB", ""),
                ("bluetooth", "Bluetooth", ""),
            ]),
            row(
                "ignored",
                "Hidden devices",
                "What the search found and you do not want to see.",
            ),
        ],
    ),
    group(
        "plant.toml",
        "equipment",
        &[
            row(
                "",
                "Equipment",
                "The pumps, valves and other equipment of the plant library.",
            ),
            row(
                "*.block",
                "Block",
                "The block of the library that drives it.",
            ),
            row(
                "*.signals",
                "Signals",
                "Each connection of the equipment and the variable that belongs to it.",
            ),
            row("*.settings", "Settings", "Such as T#10s, 4000.0 or TRUE."),
            row(
                "*.dependencies",
                "Works with",
                "The other equipment that it needs, such as its level transmitter.",
            ),
        ],
    ),
    group(SCREEN, "", SCREENS),
    group(
        "security/deploy-keys.toml",
        "keys",
        &[
            row(
                "",
                "Keys",
                "A runtime that wants signed programs takes those of these keys.",
            ),
            row("*.enabled", "On", "Programs with this key are taken."),
            row("*.id", "Name", "What the key is called."),
            row("*.secret", "Key", "Keep it secret."),
            row("*.not_after_unix", "Valid until", UNTIL),
            more("*.not_after", "Valid until", UNTIL),
        ],
    ),
    group(
        "registry.toml",
        "registry",
        &[
            row(
                "visibility",
                "Who may read it",
                "A private registry asks for its token.",
            )
            .choices(&[
                ("public", "Everybody", ""),
                ("private", "Whoever has the token", ""),
            ]),
            row(
                "auth_token",
                "Access token",
                "Left empty, the saved one is kept.",
            ),
            more("version", "Form of the file", "It is always 1."),
        ],
    ),
];

/// A point in time as the file keeps it.
const UNTIL: &str = "In seconds since the year 1970. Empty is for ever.";

const PLACES: &[Choice] = &[("left", "On the left", ""), ("right", "On the right", "")];

const SCREENS: &[Row] = &[
    row("start_page", "First page", "The page that opens first."),
    row("theme", "Colours", "How the display looks.")
        .choices(&[("light", "Light", ""), ("dark", "Dark", "")]),
    row(
        "size",
        "Size",
        "The width and the height that the pages are drawn for.",
    ),
    row("size.0", "Width", "In pixels."),
    row("size.1", "Height", "In pixels."),
    row(
        "navigation.style",
        "Choose a page",
        "How a user goes to another page.",
    )
    .choices(&[
        ("side", "A bar at the side", ""),
        ("tabs", "Tabs at the top", ""),
        ("none", "Only with buttons on the pages", ""),
    ]),
    row(
        "navigation.position",
        "Side of the bar",
        "Where the bar stands.",
    )
    .choices(PLACES)
    .when("style", &["side"]),
    row("navigation", "Pages", "How a user goes from page to page."),
    row("top_bar", "Top bar", "What stands above every page."),
    row("top_bar.title", "Title", "Such as the name of the plant."),
    row("top_bar.logo", "Logo", "A picture of the project."),
    row(
        "top_bar.page_title",
        "Name of the page",
        "Shows it beside the title.",
    ),
    row("top_bar.clock", "Clock", "Shows the time."),
    row("top_bar.alarms", "Alarms", "Shows how many there are."),
    row("top_bar.user", "User", "Shows who is logged in."),
    more("colors", "Your own colours", "In place of those of truST."),
    row(
        "colors.light",
        "Light",
        "A name such as accent, and its colour such as #1f6feb.",
    ),
    row(
        "colors.dark",
        "Dark",
        "A name such as accent, and its colour such as #1f6feb.",
    ),
    more(
        "languages",
        "Languages",
        "Those that a user can choose, such as en and de.",
    ),
    more("symbols", "Symbols", "How the equipment is drawn.").choices(&[("flat", "Flat", "")]),
];
