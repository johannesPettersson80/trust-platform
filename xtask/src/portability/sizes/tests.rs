//! Specification 52 RC-60: what a byte of a firmware counts for, on a map that is written by hand in the
//! linker's form. Every number below is added up by hand from it.
use super::*;
use trust_chips::Component;

/// A map of three sections: code in the flash, code that runs from RAM, and the region of the stack.
const MAP: &str = "\
     VMA      LMA     Size Align Out     In      Symbol
       0        0        0     1 _stack_start = 0x20010000
 8000000  8000000      100     8 .text
 8000000  8000000       40     4         /t/firmware.o:(.text._RNvA)
 8000000  8000000        0     1                 $t
 8000001  8000001       40     1                 trust_runtime_core::native::program::run
 8000040  8000040       20     4         /t/firmware.o:(.text._RNvB)
 8000041  8000041       20     1                 <trust_runtime_services::debug::Stop as core::fmt::Debug>::fmt
 8000060  8000060       20     4         /t/firmware.o:(.text._RNvC)
 8000061  8000061       20     1                 core::ptr::drop_in_place::<trust_runtime_services::runner::trace::Kept>
 8000080  8000080       30     4         /t/firmware.o:(.rodata..Lanon.1)
 8000080  8000080       30     1                 .Lanon.1
 80000b0  80000b0       40     4         /t/firmware.o:(.text._RNvD)
 80000b0  80000b0       40     1                 <[u8]>::starts_with
20000000  8000100       30     4 .fast
20000000  8000100       10     4         /t/firmware.o:(.fast.a)
20000000  8000100       10     1                 trust_memcpy
20000010  8000110        c     1         . = ALIGN(0x10)
2000001c  800011c       10     4         /lib/libnet80211.a(output.o):(.fast)
2000001c  800011c        8     1                 ieee80211_output
20000100 20000100     1000     1 .stack
20000100 20000100     1000     1         . = ORIGIN(RAM) + LENGTH(RAM)
       0        0       55     1 .debug_info
       0        0       55     1         /t/firmware.o:(.debug_info)
";

const fn section(bytes: u64, flash: bool, ram: bool) -> Section {
    Section { bytes, flash, ram }
}

fn sections() -> BTreeMap<String, Section> {
    BTreeMap::from([
        (".text".to_owned(), section(0x100, true, false)),
        (".fast".to_owned(), section(0x30, true, true)),
        (".stack".to_owned(), section(0x1000, false, true)),
    ])
}

const fn taken(flash: u64, ram: u64) -> Taken {
    Taken { flash, ram }
}

const fn component(component: Component) -> Part {
    Part::Component(component)
}

#[test]
fn each_piece_counts_for_the_part_that_its_symbol_names() {
    // A function of Rust's library counts for the type of truST's that it is written for, and one without
    // such a type is shared. What runs from RAM counts twice. The constant without a name, the last 16 bytes
    // of `.text`, and in `.fast` the gap of 12 bytes and the last 4 are no part's, and the stack is the
    // layout's. Catches a piece that is counted for the first crate of its name, code in RAM that is missing
    // in one of the two, a gap that vanishes, and debug information that counts although no chip holds it.
    let sizes = Sizes::count(MAP, &sections()).expect("the map reads");
    let expected = BTreeMap::from([
        (component(Component::Engine), taken(0x40, 0)),
        (component(Component::Debug), taken(0x20, 0)),
        (component(Component::Traces), taken(0x20, 0)),
        (Part::Platform, taken(0x10, 0x10)),
        (Part::Network, taken(0x10, 0x10)),
        (Part::Shared, taken(0x40, 0)),
        (Part::Unnamed, taken(0x30 + 0x10 + 0x10, 0x10)),
    ]);
    assert_eq!(sizes.parts, expected);
    assert_eq!(sizes.memory, taken(0, 0x1000));
    let all: u64 = sizes.parts.values().map(|part| part.flash).sum();
    assert_eq!(all, 0x130, "every byte of the flash counts once");
}

#[test]
fn what_the_layout_sets_aside_is_no_parts() {
    // The heap is a variable of the ESP32-C6's firmware, whatever the compiler writes behind its name, and
    // a region without a section on the STM32U5A9: 1 MiB of heap and 78 KiB of stack, whose addresses its linker
    // script gives. Catches a heap that counts for the code beside it, RAM that is in no line of the report,
    // and a stack that counts twice because it has a section and symbols.
    let heap = "trust_esp32c6[4c0f]::memory::HEAP_MEMORY";
    assert!(parts::is_set_aside(".bss", Some(heap)));
    assert!(parts::is_set_aside(".stack", None));
    let other = "trust_esp32c6::memory::HEAP";
    assert!(!parts::is_set_aside(".bss", Some(other)));
    assert!(!parts::is_set_aside(".bss", None));

    let symbols = BTreeMap::from([
        ("_stack_end", 0x2025_C800),
        ("_stack_start", 0x2027_0000),
        ("_heap_start", 0x2000_0000),
        ("_heap_end", 0x2010_0000),
    ]);
    let data = (0x2010_0000, 0x800);
    assert_eq!(regions(&symbols, &[data]), 1_048_576 + 79_872);
    let stack = (0x2025_C800, 0x13800);
    assert_eq!(regions(&symbols, &[data, stack]), 1_048_576);
    assert_eq!(regions(&BTreeMap::new(), &[data]), 0);
}

#[test]
fn a_map_that_is_not_the_images_is_refused() {
    // Catches a report of another build's map, which gives a section another size or no piece at all.
    let mut other = sections();
    other.insert(".text".to_owned(), section(0x101, true, false));
    let error = Sizes::count(MAP, &other).expect_err("the map gives the section another size");
    assert_eq!(
        error.to_string(),
        "the section .text has 257 bytes in the firmware and 256 in the linker's map: it is another link's"
    );
    let mut other = sections();
    other.insert(".data".to_owned(), section(8, true, true));
    let error = Sizes::count(MAP, &other).expect_err("the map has no such section");
    assert!(error.to_string().contains("section .data"), "{error}");
}

#[test]
fn code_that_no_part_has_is_named() {
    // Catches a new module of truST's or a new C library that slips into another part of the report.
    let module = Some("trust_runtime_services::new_module::run");
    let error = parts::part_of("/t/firmware.o:(.text)", module).expect_err("no part has it");
    assert!(
        error.to_string().starts_with(
            "`trust_runtime_services::new_module::run` is in the firmware and belongs to no part"
        ),
        "{error}"
    );
    let error =
        parts::part_of("/l/libble_app.a(x.o):(.text)", None).expect_err("no part has the library");
    assert!(
        error.to_string().starts_with("the library ble_app is in"),
        "{error}"
    );
}

#[test]
fn a_symbol_counts_for_the_longest_entry_that_fits() {
    // Rows worked out from the table by hand. Catches a module that counts for its crate, a crate whose name
    // only begins like another's, a path behind Rust's own, and names of C.
    let object = "/t/firmware.o:(.text)";
    let compiled = "/l/libcompiler_builtins-0af3.rlib(math.o):(.text)";
    for (from, symbol, part) in [
        (
            object,
            "trust_runtime_services::runner::Runner::step",
            component(Component::Engine),
        ),
        (
            object,
            "trust_runtime_services::runner::install::{closure#0}",
            component(Component::Deploy),
        ),
        (
            object,
            "trust_runtime_services::io_drivers::mqtt::connect",
            Part::Drivers,
        ),
        (
            object,
            "trust_runtime_services::io_drivers::pwm::Duty::set",
            component(Component::Pwm),
        ),
        (object, "trust_platform_stm32u5::usb::poll", Part::Platform),
        (
            object,
            "<alloc::vec::Vec<smoltcp::iface::Route> as core::clone::Clone>::clone",
            Part::Network,
        ),
        (
            object,
            "serde_json::de::from_str::<trust_runtime_services::protocol::Request>",
            Part::Shared,
        ),
        (object, "<str>::trim", Part::Shared),
        (object, "Reset", Part::Platform),
        (object, "__esp_radio_strdup", Part::Network),
        (object, "OUTLINED_FUNCTION_12", Part::Unnamed),
        (compiled, "__udivdi3", Part::Shared),
    ] {
        assert_eq!(
            parts::part_of(from, Some(symbol)).expect(symbol),
            part,
            "{symbol}"
        );
    }
    assert_eq!(
        parts::part_of(object, None).expect("no name"),
        Part::Unnamed
    );
}

#[test]
fn a_firmware_over_its_limits_is_refused_with_every_part_of_them() {
    // Exactly the limit passes, one byte more does not; one refusal names all that is wrong. Catches a
    // limit that is off by one KiB, a refusal of the first finding alone, and a limit that stands for
    // nothing after a part has left the firmware.
    let engine = component(Component::Engine);
    let limits = |flash_kib, ram_kib| BTreeMap::from([(engine, Size { flash_kib, ram_kib })]);
    let sizes = |flash, ram| Sizes {
        parts: BTreeMap::from([(engine, taken(flash, ram))]),
        memory: taken(0, 1 << 20),
    };
    sizes(2048, 1024)
        .check("esp32c6", &limits(2, 1))
        .expect("what the limits allow");
    let mut other = limits(2, 1);
    let size = Size {
        flash_kib: 9,
        ram_kib: 9,
    };
    other.insert(Part::Drivers, size);
    let mut large = sizes(2049, 1025);
    large.parts.insert(Part::Network, taken(1, 0));
    let error = large.check("esp32c6", &other).expect_err("four findings");
    assert_eq!(
        error.to_string(),
        "the firmware does not keep to [firmware.sizes] of chips/esp32c6.toml (specification 52 RC-60):\n  \
         engine takes 2049 bytes of the flash, its limit is 2 KiB\n  \
         engine takes 1025 bytes of the RAM, its limit is 1 KiB\n  \
         network has no limits\n  \
         drivers has limits, and the firmware has none of it"
    );
}

#[test]
fn the_report_gives_bytes_and_the_table_kibibytes() {
    let engine = component(Component::Engine);
    let limits = BTreeMap::from([(
        engine,
        Size {
            flash_kib: 3,
            ram_kib: 1,
        },
    )]);
    let sizes = Sizes {
        parts: BTreeMap::from([(engine, taken(2560, 100)), (Part::Unnamed, taken(1024, 0))]),
        memory: taken(0, 4096),
    };
    assert_eq!(
        sizes.json(&limits),
        json!({
            "engine": { "flash": 2560, "ram": 100, "flash_limit": 3072, "ram_limit": 1024 },
            "unnamed": { "flash": 1024, "ram": 0 },
            "memory": { "flash": 0, "ram": 4096 },
        })
    );
    let table = sizes.table();
    let rows: Vec<Vec<&str>> = table
        .lines()
        .map(|row| row.split_whitespace().collect())
        .collect();
    assert_eq!(
        rows,
        [
            vec!["part", "flash", "KiB", "RAM", "KiB"],
            vec!["engine", "2.5", "0.0"],
            vec!["unnamed", "1.0", "0.0"],
            vec!["memory", "0.0", "4.0"],
            vec!["all", "3.5", "4.0"],
        ]
    );
}
