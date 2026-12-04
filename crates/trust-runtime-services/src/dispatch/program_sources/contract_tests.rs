//! `program.sources` through the dispatcher (specification 34 §11.2; specification 44 §5.2,
//! §5.3). Each SHA-256 below was worked out with `sha256sum` from the text beside it.

use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use serde_json::{json, Value};
use trust_runtime_core::native::image::{
    AreaRecord, CodeImage, EntryRecord, FileRecord, Image, ImageWriter, IoBindRecord, MemoryFigure,
    RetainRecord, SectionId, StmtRecord, StringPool, SymbolRecord, Target, TaskRecord, TypeRecord,
    NONE,
};

use super::Program;
use crate::dispatch::prepare_line;
use crate::tests::fake_host::FakeHost;

/// The text of `src/pump.st`, 25 bytes.
const PUMP: &str = "PROGRAM Pump\nEND_PROGRAM\n";
/// The SHA-256 of [`PUMP`].
const PUMP_SHA256: &str = "f5c1cf48b81f8011fbb41be1a5637de623ebe6db681d532c8ec44dc8fb973e67";
/// The text of `src/alarms.st`, 27 bytes.
const ALARMS: &str = "PROGRAM Alarms\nEND_PROGRAM\n";
/// The SHA-256 of [`ALARMS`].
const ALARMS_SHA256: &str = "09886f9059763d43f58b673e4cf4ccf4aed7fc67e1e15542cd6beca00f62e17b";
/// The hash of the sources that the images' headers carry: 32 bytes of `0x5a`, which is no file's
/// SHA-256, so a reply that takes it from anywhere but the header shows.
const SOURCE_HASH: [u8; 32] = [0x5a; 32];
/// [`SOURCE_HASH`] as 64 hexadecimal digits.
const SOURCE_SHA256: &str = "5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a";

fn answer(host: &FakeHost) -> Value {
    let request = json!({"id": 1, "type": "program.sources"}).to_string();
    let line = prepare_line(&request, host, None).response;
    serde_json::from_str(&line).expect("every reply is JSON")
}

/// An image whose `FILES` table names `files` in their order, each a label and the text the image
/// holds for it, if any (specification 44 §5.3): `SOURCE` holds the texts one after another, and an
/// image without a text has no `SOURCE`. The other sections an image must hold are empty (§5.3).
fn image(files: &[(&str, Option<&str>)]) -> Vec<u8> {
    let mut strings = StringPool::new();
    let mut texts = Vec::new();
    let records: Vec<FileRecord> = files
        .iter()
        .map(|&(label, text)| {
            let (source_offset, source_length) = text.map_or((NONE, 0), |text| {
                let offset = u32::try_from(texts.len()).expect("a short text");
                texts.extend_from_slice(text.as_bytes());
                (offset, u32::try_from(text.len()).expect("a short text"))
            });
            FileRecord {
                label: strings.add(label),
                source_offset,
                source_length,
            }
        })
        .collect();
    let mut writer = ImageWriter::new(
        Target::this_cpu().unwrap_or(Target::X86_64),
        u16::try_from(trust_plc_abi::INTERFACE_VERSION).expect("a 16-bit interface version"),
    );
    writer.source_hash = SOURCE_HASH;
    writer.module(CodeImage {
        code: vec![0; 64],
        rodata: Vec::new(),
        rodata_distance: 64,
    });
    writer.table::<EntryRecord>(&[], &[]);
    writer.table::<AreaRecord>(&[], &[]);
    writer.section(SectionId::Init, Vec::new());
    writer.table::<TaskRecord>(&[], &[]);
    writer.table::<IoBindRecord>(&[], &[]);
    writer.table::<SymbolRecord>(&[], &[]);
    writer.table::<TypeRecord>(&[], &[]);
    writer.table::<StmtRecord>(&[], &[]);
    writer.table::<RetainRecord>(&[], &[]);
    writer.table(&records, &[]);
    if !texts.is_empty() {
        writer.section(SectionId::Source, texts);
    }
    writer.section(SectionId::MemFig, MemoryFigure::default().bytes().to_vec());
    writer.section(SectionId::Strings, strings.into_bytes());
    writer.finish().expect("the image builds")
}

#[test]
fn program_sources_names_each_file_with_the_sha256_of_its_text_in_the_file_tables_order() {
    // Specification 34 §11.2: each file by its label with the SHA-256 of its text, in the order of
    // the `FILES` table, and the header's hash. `src/pump.st` comes first though it sorts last, so a
    // reply sorted by label shows; the texts differ, so a text given to the other file's record, a
    // hash of the label or of both texts together shows too.
    let mut host = FakeHost::running();
    host.program_image = Some(image(&[
        ("src/pump.st", Some(PUMP)),
        ("src/alarms.st", Some(ALARMS)),
    ]));
    let reply = answer(&host);
    assert_eq!(reply["ok"], json!(true), "{reply}");
    assert_eq!(
        reply["result"],
        json!({"program": {
            "source_sha256": SOURCE_SHA256,
            "files": [
                {"label": "src/pump.st", "sha256": PUMP_SHA256},
                {"label": "src/alarms.st", "sha256": ALARMS_SHA256},
            ],
        }})
    );
}

#[test]
fn a_file_whose_text_the_image_does_not_hold_has_no_sha256() {
    // A file whose record names no text has `sha256: null`, not the SHA-256 of an empty text
    // (`e3b0c442…`), which would claim the program's file is empty; the next file's text is still
    // found. An image without any text, as a chip's is by default, names every file with `null`.
    let mut host = FakeHost::running();
    host.program_image = Some(image(&[
        ("src/pump.st", None),
        ("src/alarms.st", Some(ALARMS)),
    ]));
    let reply = answer(&host);
    assert_eq!(
        reply["result"]["program"]["files"],
        json!([
            {"label": "src/pump.st", "sha256": null},
            {"label": "src/alarms.st", "sha256": ALARMS_SHA256},
        ]),
        "{reply}"
    );
    host.program_image = Some(image(&[("src/pump.st", None)]));
    let reply = answer(&host);
    assert_eq!(
        reply["result"],
        json!({"program": {
            "source_sha256": SOURCE_SHA256,
            "files": [{"label": "src/pump.st", "sha256": null}],
        }}),
        "{reply}"
    );
}

#[test]
fn program_sources_answers_null_while_the_runtime_holds_no_program() {
    // A runtime without a program answers `{program: null}`, a success: an error would read as a
    // runtime that cannot answer, and an empty list as a program built from no files.
    let host = FakeHost::running();
    let reply = answer(&host);
    assert_eq!(reply["ok"], json!(true), "{reply}");
    assert_eq!(reply["result"], json!({"program": null}));
}

#[test]
fn the_room_asked_for_holds_the_reply_text_with_its_escaped_labels() {
    // Specification 34 §7.4: the heap is asked for the room of the reply's text before it is
    // written, so the room must hold the text. JSON escapes a quote and a backslash: the label
    // `a"\b.st`, 7 bytes, is written `a\"\\b.st`, 9 bytes. The text is 107 bytes without its files
    // and 89 bytes for a file with a SHA-256 without its label, less the comma after the last file:
    // 107 + 89 + 9 - 1 = 204 bytes. The room asked for is 107 + 89 + 2 x 7 = 210 bytes; one that
    // counts the label once, 203 bytes, would not hold the text.
    let bytes = image(&[("a\"\\b.st", Some(PUMP))]);
    let mut host = FakeHost::running();
    host.program_image = Some(bytes.clone());
    let reply = answer(&host);
    let text = serde_json::to_string(&reply["result"]).expect("the result is JSON");
    assert_eq!(text.len(), 204, "{text}");
    let image = Image::parse(&bytes).expect("the image parses");
    let program = Program {
        image: &image,
        files: image.table::<FileRecord>().expect("the file table reads"),
    };
    assert_eq!(program.text_bytes(), 210);
}
