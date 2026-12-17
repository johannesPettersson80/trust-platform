//! The settings tables of the reference pages of `runtime.toml` (specification 25 §12.7). Each
//! expected value is worked out by hand from that section and from the descriptions of the file.

use std::fs;
use std::path::Path;

use super::*;

/// The pages of `runtime.toml`: its reference page, and Runtime Cloud Profiles, which holds the
/// tables of `[runtime.cloud]` and its sections.
const RUNTIME_TOML_PAGES: [&str; 2] = [
    "docs/public/reference/config/runtime-toml.md",
    "docs/public/reference/config/runtime-cloud.md",
];

fn runtime_toml() -> Value {
    trust_runtime::config::runtime_toml_schema()
}

/// The table of the section `name` of `runtime.toml`.
fn table_of_section(root: &Value, name: &str) -> String {
    let sections = sections(root);
    let (_, section) = sections
        .iter()
        .find(|(known, _)| known == name)
        .unwrap_or_else(|| panic!("no section `{name}`"));
    table(root, section)
}

/// `[runtime.tls]` has five settings, which its table lists A to Z, each with its kind, its default
/// and its description. `mode` takes fixed choices, so its values follow its description, each with
/// what it means and its other spelling; its default is the value as the file writes it, in
/// quotes; `require_remote` is `true` or `false`; the paths have no default. Wrong behaviour
/// caught: a setting left out, the order of the file's struct in place of the names', a default
/// shown as the description says it rather than as a value, and the values or the other spelling
/// `self_managed` left out.
#[test]
fn a_sections_table_lists_its_settings_by_name_with_kind_default_and_values() {
    assert_eq!(
        table_of_section(&runtime_toml(), "runtime.tls"),
        "| Setting | Kind | Default | Description |\n\
         | --- | --- | --- | --- |\n\
         | `ca_path` | text | — | The CA bundle of your site, a PEM file. Needed when `mode` is \
         `provisioned`. When this runtime calls another runtime over HTTPS it trusts only the \
         certificates of this bundle; without it, it trusts the public roots. |\n\
         | `cert_path` | text | — | The server certificate, a PEM file. Needed unless `mode` is \
         `disabled`. A relative path is in the project folder. |\n\
         | `key_path` | text | — | The private key of the certificate, a PEM file. Needed unless \
         `mode` is `disabled`. A relative path is in the project folder. |\n\
         | `mode` | text | `\"disabled\"` | Whether the web server and the mesh have a certificate \
         for TLS, and where it comes from. Anything but `disabled` needs `cert_path` and \
         `key_path`. Values: **`\"disabled\"`**: TLS is off. **`\"self-managed\"`**: A \
         certificate and key that you supply. Also written `self_managed`. \
         **`\"provisioned\"`**: A certificate from your site's PKI. Also needs `ca_path`. |\n\
         | `require_remote` | `true` or `false` | `false` | When `true`, the web server and the \
         mesh must use TLS (`tls = true`) when they are on and listen on an address that is not a \
         loopback address; otherwise the project is refused. |\n"
    );
}

/// A setting that its section must give says `required` in place of a default, and a section
/// within the section is a row of its own kind: `[resource]` must give `name` and
/// `cycle_interval_ms`, takes `max_statements_per_scan` with its default `1000000`, and holds the
/// list of sections `tasks`, whose default, "none.", loses the full stop of its one sentence.
/// Wrong behaviour caught: a required setting shown as optional with no default, a default with
/// the full stop of its sentence, and a list of sections left out of its section's table.
#[test]
fn a_required_setting_says_so_and_a_list_of_sections_is_a_row() {
    let table = table_of_section(&runtime_toml(), "resource");
    let rows: Vec<&str> = table.lines().skip(2).collect();
    let starts: Vec<String> = rows
        .iter()
        .map(|row| row.split(" | ").take(3).collect::<Vec<_>>().join(" | "))
        .collect();
    assert_eq!(
        starts,
        [
            "| `cycle_interval_ms` | whole number | required",
            "| `max_statements_per_scan` | whole number | `1000000`",
            "| `name` | text | required",
            "| `tasks` | list of sections | none",
        ]
    );
}

/// A `|` in a description is written `\|`, so that it ends no cell of the table, and a default of
/// one value in a code span is that value. Wrong behaviour caught: a description such as one of a
/// pattern `a|b` that splits its row into more cells than the table has.
#[test]
fn a_bar_in_a_description_ends_no_cell() {
    let section = serde_json::json!({
        "type": "object",
        "properties": {
            "pattern": { "type": "string", "description": "Matches `a|b`. Absent: `a`." }
        }
    });
    assert_eq!(
        table(&section, &section),
        "| Setting | Kind | Default | Description |\n\
         | --- | --- | --- | --- |\n\
         | `pattern` | text | `a` | Matches `a\\|b`. |\n"
    );
}

/// The sections of `runtime.toml` are every table below the file's own, by their full names, and
/// the entries of each list of tables, named with `[]` as the hover names them, A to Z below each
/// section. A table of names and texts, such as the mesh's `subscribe`, and a list of texts are no
/// sections. Wrong behaviour caught: a section of the file without a table on its pages (the page
/// of `runtime.toml` had no `[runtime.realtime]`, checklist G591), the file's own table counted as
/// a section, and a table of names taken for a section.
#[test]
fn the_sections_are_every_table_below_the_files_own_and_each_entry_of_a_list_of_tables() {
    let root = runtime_toml();
    let names: Vec<String> = sections(&root).into_iter().map(|(name, _)| name).collect();
    assert_eq!(
        names,
        [
            "bundle",
            "resource",
            "resource.tasks[]",
            "runtime",
            "runtime.ads",
            "runtime.ads_server",
            "runtime.ads_server.clients[]",
            "runtime.cloud",
            "runtime.cloud.links",
            "runtime.cloud.links.transports[]",
            "runtime.cloud.wan",
            "runtime.cloud.wan.allow_write[]",
            "runtime.control",
            "runtime.deploy",
            "runtime.discovery",
            "runtime.enip",
            "runtime.events",
            "runtime.fault",
            "runtime.identify",
            "runtime.log",
            "runtime.mesh",
            "runtime.observability",
            "runtime.observability.alerts[]",
            "runtime.opcua",
            "runtime.opcua_client",
            "runtime.openot",
            "runtime.openot.persistence",
            "runtime.openot.persistence.influxdb3",
            "runtime.openot.persistence.mysql",
            "runtime.openot.persistence.postgresql",
            "runtime.openot.persistence.sqlite",
            "runtime.openot.persistence.sqlserver",
            "runtime.openot.persistence.timescaledb",
            "runtime.realtime",
            "runtime.retain",
            "runtime.s7",
            "runtime.sockets",
            "runtime.tls",
            "runtime.trace",
            "runtime.watchdog",
            "runtime.web",
            "runtime.web.hmi",
            "runtime.web.hmi.user[]",
            "runtime.web.hmi.write[]",
        ]
    );
}

/// A table stands between the line that names its sections and the line below it, with a blank
/// line on each side, and the text around it stays as written; sections with the same settings
/// share one table. Wrong behaviour caught: an old table kept beside the new one, the text after a
/// table dropped, and the lines that the page does not show rewritten.
#[test]
fn a_table_is_written_between_its_lines_and_the_text_around_it_stays() {
    let root = runtime_toml();
    let page = "# Title\n\nText before.\n\n<!-- settings: runtime.deploy -->\n| old |\n\
                <!-- /settings -->\n\nText after.\n\n<!-- settings: \
                runtime.openot.persistence.postgresql runtime.openot.persistence.sqlserver -->\n\
                <!-- /settings -->\n";
    let (written, shown) = with_tables(&root, page).expect("the page's tables");
    let deploy = table_of_section(&root, "runtime.deploy");
    let remote = table_of_section(&root, "runtime.openot.persistence.postgresql");
    assert_eq!(
        written,
        format!(
            "# Title\n\nText before.\n\n<!-- settings: runtime.deploy -->\n\n{deploy}\n\
             <!-- /settings -->\n\nText after.\n\n<!-- settings: \
             runtime.openot.persistence.postgresql runtime.openot.persistence.sqlserver -->\n\n\
             {remote}\n<!-- /settings -->\n"
        )
    );
    assert_eq!(
        shown,
        [
            "runtime.deploy",
            "runtime.openot.persistence.postgresql",
            "runtime.openot.persistence.sqlserver",
        ]
    );
    assert_eq!(with_tables(&root, &written), Ok((written.clone(), shown)));
}

/// A line that names no section of the file, sections that share a table but have different
/// settings, and a table without the line below it are each refused with what is wrong. Wrong
/// behaviour caught: a misspelt section that quietly shows no table, two different sections
/// shown as one, and the rest of the page swallowed by a table that never ends.
#[test]
fn a_table_of_no_section_of_different_sections_or_without_its_end_is_refused() {
    let root = runtime_toml();
    for (page, refusal) in [
        (
            "<!-- settings: runtime.tsl -->\n<!-- /settings -->\n",
            "`runtime.tsl` is no section of the file",
        ),
        (
            "<!-- settings: runtime.tls runtime.deploy -->\n<!-- /settings -->\n",
            "`runtime.tls` and `runtime.deploy` have different settings, so each needs a table \
             of its own",
        ),
        (
            "<!-- settings: runtime.tls -->\nText that follows.\n",
            "the table of `runtime.tls` has no line `<!-- /settings -->`",
        ),
    ] {
        assert_eq!(with_tables(&root, page), Err(refusal.to_owned()), "{page}");
    }
}

/// The reference pages of `runtime.toml` show each section of the file in one table, written from
/// the descriptions that the hover shows. Run this test with `TRUST_WRITE_REFERENCE_TABLES=1` to
/// write the tables. Wrong behaviour caught: a page whose tables differ from the descriptions, as
/// the page of `runtime.toml` did (checklist G591), a section of the file with no table, and a
/// section with two.
#[test]
fn the_reference_pages_show_every_section_of_runtime_toml_as_its_descriptions_give_it() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the repository");
    let root = runtime_toml();
    let write = std::env::var_os("TRUST_WRITE_REFERENCE_TABLES").is_some();
    let mut shown = Vec::new();
    let mut differing = Vec::new();
    for page in RUNTIME_TOML_PAGES {
        let path = repository.join(page);
        let text = fs::read_to_string(&path).expect("the reference page");
        let (written, names) =
            with_tables(&root, &text).unwrap_or_else(|problem| panic!("{page}: {problem}"));
        shown.extend(names);
        if written != text {
            if write {
                fs::write(&path, &written).expect("the page is written");
            }
            differing.push(page);
        }
    }
    let sections: Vec<String> = sections(&root).into_iter().map(|(name, _)| name).collect();
    let missing: Vec<&String> = sections
        .iter()
        .filter(|name| !shown.contains(name))
        .collect();
    assert!(
        missing.is_empty(),
        "sections of runtime.toml without a table on its reference pages: {missing:?}"
    );
    let mut twice: Vec<&String> = shown
        .iter()
        .filter(|name| shown.iter().filter(|other| other == name).count() > 1)
        .collect();
    twice.dedup();
    assert!(
        twice.is_empty(),
        "sections of runtime.toml with more than one table: {twice:?}"
    );
    assert!(
        write || differing.is_empty(),
        "the tables of {differing:?} differ from the descriptions of runtime.toml; run this test \
         with TRUST_WRITE_REFERENCE_TABLES=1 to write them"
    );
}
