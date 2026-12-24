//! The settings of a runtime's own work: its program, its access and its diagnostics.

use super::{group, more, row, Group, ON};

const FILE: &str = "runtime.toml";

/// What truST does no longer, and what stays in the file for older projects.
const NOTHING: &str = "Does nothing any more. It stays so that older projects open.";

/// How often the runtime starts a program again that keeps failing, and what follows then.
const THREE_TIMES: &str =
    "At most three times in a row. Then the outputs take their safe values, and the program stays stopped.";

pub(super) const GROUPS: &[Group] = &[
    group(
        FILE,
        "resource",
        &[
            row(
                "cycle_interval_ms",
                "Cycle time",
                "How often the program runs.",
            ),
            row(
                "name",
                "Resource",
                "The resource of the program that runs here, by the name that the program gives it.",
            ),
            more(
                "max_statements_per_scan",
                "Most steps in a cycle",
                "A cycle with more steps counts as endless, and the runtime ends it.",
            ),
            more("tasks", "Tasks", "Does nothing: the program itself says which tasks it has."),
            row("tasks.*.name", "Name", "What the task is called."),
            row("tasks.*.interval_ms", "Interval", "How often the task runs."),
            row("tasks.*.priority", "Priority", "0 is the most urgent."),
            row(
                "tasks.*.programs",
                "Programs",
                "The program instances that the task runs.",
            ),
            row(
                "tasks.*.single",
                "Starts on variable",
                "The variable whose change starts the task.",
            ),
        ],
    ),
    group(
        FILE,
        "runtime",
        &[more("execution_backend", "Execution backend", NOTHING)],
    ),
    group(
        FILE,
        "bundle",
        &[more("version", "Form of the file", "It is always 1.")],
    ),
    group(
        FILE,
        "runtime.retain",
        &[
            row(
                "mode",
                "Keep values",
                "Whether the RETAIN variables survive a restart and a power cut.",
            )
            .choices(&[("none", "No", ""), ("file", "In a file", "")]),
            row(
                "path",
                "File",
                "Where the values are kept. A relative path starts in the runtime's folder.",
            )
            .when("mode", &["file"]),
            row(
                "save_interval_ms",
                "Saves every",
                "How often the values go into the file.",
            )
            .when("mode", &["file"]),
        ],
    ),
    group(
        FILE,
        "runtime.watchdog",
        &[
            row("enabled", "On", "Watches that every cycle ends in time."),
            row(
                "timeout_ms",
                "Longest cycle",
                "A cycle that takes longer counts as a failure.",
            )
            .when("enabled", ON),
            row(
                "action",
                "When a cycle takes too long",
                "What the runtime does then.",
            )
            .choices(&[
                (
                    "halt",
                    "Stop with safe outputs",
                    "The outputs take their safe values, and the program stays stopped.",
                ),
                (
                    "safe_halt",
                    "Stop with safe outputs",
                    "The outputs take their safe values, and the program stays stopped.",
                ),
                ("restart", "Start the program again", THREE_TIMES),
            ])
            .when("enabled", ON),
            row(
                "hang_action",
                "When a cycle never ends",
                "What the runtime does when the program hangs for good.",
            )
            .choices(&[
                (
                    "fault",
                    "Report it",
                    "The runtime can still be reached. Restart it to go on.",
                ),
                (
                    "abort",
                    "End the runtime",
                    "The computer can then start it again by itself.",
                ),
            ])
            .when("enabled", ON),
        ],
    ),
    group(
        FILE,
        "runtime.fault",
        &[row(
            "policy",
            "When the program fails",
            "What the runtime does after an error in the program, such as a division by zero.",
        )
        .choices(&[
            ("halt", "Stop the program", "The outputs keep their last values."),
            (
                "safe_halt",
                "Stop with safe outputs",
                "The outputs take their safe values, and the program stays stopped.",
            ),
            ("restart", "Start the program again", THREE_TIMES),
        ])],
    ),
    group(
        "io.toml",
        "io.safe_state",
        &[
            row(
                "",
                "Safe outputs",
                "What each output is set to when a failure stops the program.",
            ),
            row(
                "*.address",
                "Output",
                "Such as %QX0.0 for a bit or %QW2 for a word.",
            ),
            row(
                "*.value",
                "Safe value",
                "TRUE or FALSE for a bit, a whole number for a word.",
            ),
        ],
    ),
    group(
        FILE,
        "runtime.realtime",
        &[
            row(
                "enabled",
                "On",
                "Asks the computer at the start for what a punctual cycle needs.",
            ),
            row(
                "require_preempt_rt_kernel",
                "Needs a real-time kernel",
                "Starts only on a Linux whose kernel is made for real time.",
            )
            .when("enabled", ON),
            row(
                "lock_memory",
                "Keep it in memory",
                "Linux then never moves the runtime's memory to the disk.",
            )
            .when("enabled", ON),
            row(
                "scheduler",
                "Processor time",
                "How Linux shares the processor between this runtime and other programs.",
            )
            .choices(&[
                ("other", "Shared", "The runtime waits its turn like any other program."),
                (
                    "fifo",
                    "Before others",
                    "The runtime goes first, for as long as its cycle takes.",
                ),
                (
                    "rr",
                    "Before others, in turns",
                    "The runtime goes first and shares with programs of the same priority.",
                ),
            ])
            .when("enabled", ON),
            row(
                "priority",
                "Priority",
                "The higher number goes first.",
            )
            .when("scheduler", &["fifo", "rr"]),
            row(
                "cpu_affinity",
                "Processor cores",
                "The cores that the program runs on, counted from 0. With none, Linux chooses.",
            )
            .when("enabled", ON),
            row(
                "strict",
                "Stop on a warning",
                "Does not start when the computer cannot give one of these.",
            )
            .when("enabled", ON),
        ],
    ),
    group(
        FILE,
        "runtime.control",
        &[
            row(
                "auth_token",
                "Access token",
                "The secret that lets somebody start, stop and change this runtime.",
            ),
            row(
                "mode",
                "Used for",
                "In development, Pause stops inside the program, and debugging is allowed.",
            )
            .choices(&[
                ("production", "Production", ""),
                ("debug", "Development", ""),
            ]),
            row(
                "debug_enabled",
                "Allow debugging",
                "Whoever has the token can pause the program and set its variables.",
            ),
            row(
                "endpoint",
                "Listens at",
                "tcp:// and a port for this computer, tls:// with address and port for others.",
            ),
            more(
                "start_paused",
                "Start paused",
                "The program waits for Resume. It needs debugging.",
            ),
        ],
    ),
    group(
        FILE,
        "runtime.tls",
        &[
            row(
                "mode",
                "Certificate",
                "Where the certificate comes from that this runtime encrypts with.",
            )
            .choices(&[
                ("disabled", "None", ""),
                ("self-managed", "My own", ""),
                ("provisioned", "From my company", ""),
            ]),
            row(
                "cert_path",
                "Certificate file",
                "A PEM file. A relative path starts in the project's folder.",
            )
            .when("mode", CERTIFICATE),
            row(
                "key_path",
                "Private key",
                "The PEM file with the key of the certificate.",
            )
            .when("mode", CERTIFICATE),
            row(
                "ca_path",
                "Trusted certificates",
                "The PEM file of your company's certificate authority.",
            )
            .when("mode", CERTIFICATE),
            row(
                "require_remote",
                "Only encrypted from outside",
                "The web pages and the links to other runtimes must then be encrypted.",
            ),
        ],
    ),
    group(
        FILE,
        "runtime.deploy",
        &[
            row(
                "require_signed",
                "Only signed programs",
                "Takes a program only with the signature of a trusted key.",
            ),
            row(
                "keyring_path",
                "Trusted keys",
                "The file with the keys. A relative path starts in the project's folder.",
            )
            .when("require_signed", ON),
        ],
    ),
    group(
        FILE,
        "runtime.discovery",
        &[
            row(
                "enabled",
                "On",
                "Takes part in the search for devices on the network.",
            ),
            row(
                "advertise",
                "Can be found",
                "Answers when another computer searches.",
            )
            .when("enabled", ON),
            row(
                "service_name",
                "Name in the search",
                "What others see when they find this runtime.",
            )
            .when("enabled", ON),
            more(
                "interfaces",
                "Network ports",
                "Where it can be found, such as eth0. With none, on all of them.",
            )
            .when("enabled", ON),
            more(
                "host_group",
                "Group",
                "A word that sorts many runtimes in a list, such as Hall 2.",
            )
            .when("enabled", ON),
        ],
    ),
    group(
        FILE,
        "runtime.log",
        &[row(
            "level",
            "Write down",
            "How much the runtime writes into its log.",
        )
        .choices(&[
            ("error", "Errors", ""),
            ("warn", "Errors and warnings", ""),
            ("info", "What happens", "Errors, warnings and the steps of the runtime."),
            ("debug", "Details", "For finding a fault."),
            ("trace", "Everything", "For a short time only: the log grows fast."),
        ])],
    ),
    group(
        FILE,
        "runtime.events",
        &[row(
            "capacity",
            "Events to keep",
            "When there are more, the oldest go.",
        )],
    ),
    group(
        FILE,
        "runtime.trace",
        &[row(
            "flight_recorder",
            "Cycles kept for a fault",
            "They show what led to the fault. 0 keeps none.",
        )],
    ),
    group(
        FILE,
        "runtime.observability",
        &[
            row(
                "enabled",
                "On",
                "Records variables over time and raises alerts.",
            ),
            row("mode", "Record", "Which variables are recorded.")
                .choices(&[
                    ("all", "Every variable", ""),
                    ("allowlist", "Only some", ""),
                ])
                .when("enabled", ON),
            row(
                "include",
                "Variables",
                "Such as P1.Level, or P1.* for everything of P1.",
            )
            .when("mode", &["allowlist"]),
            row(
                "sample_interval_ms",
                "Records every",
                "How often the values are recorded.",
            )
            .when("enabled", ON),
            row(
                "alerts",
                "Alerts",
                "Each one watches a recorded variable and tells when it passes a limit.",
            )
            .when("enabled", ON),
            row("alerts.*.name", "Name", "What the alert is called."),
            row(
                "alerts.*.variable",
                "Variable",
                "A recorded variable, such as P1.Pressure.",
            ),
            row(
                "alerts.*.above",
                "Above",
                "Raises the alert when the value is higher.",
            ),
            row(
                "alerts.*.below",
                "Below",
                "Raises the alert when the value is lower.",
            ),
            row(
                "alerts.*.debounce_samples",
                "After how many values",
                "So many recorded values in a row must be outside the limit.",
            ),
            row(
                "alerts.*.hook",
                "Tells",
                "log for the runtime's log, a web address, or a file.",
            ),
            more(
                "max_entries",
                "Values to keep",
                "When there are more, the oldest go.",
            )
            .when("enabled", ON),
            more(
                "history_path",
                "File",
                "Where the values are kept. A relative path starts in the runtime's folder.",
            )
            .when("enabled", ON),
            more(
                "prometheus_enabled",
                "Page for Prometheus",
                "Shows the runtime's numbers on a page of its web server.",
            )
            .when("enabled", ON),
            more(
                "prometheus_path",
                "Address of that page",
                "It starts with '/'.",
            )
            .when("prometheus_enabled", ON),
        ],
    ),
    group(
        FILE,
        "runtime.identify",
        &[row(
            "output",
            "Output that blinks",
            "An output that the program does not use, such as %QX0.7. Identify blinks it.",
        )],
    ),
];

const CERTIFICATE: &[&str] = &["self-managed", "provisioned"];
