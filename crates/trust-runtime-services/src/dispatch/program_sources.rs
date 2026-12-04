//! `program.sources`: the sources of the program the runtime holds, each by its label and the
//! SHA-256 of the text its image keeps, and the hash of them all that the image's header carries
//! (specification 34 §11.2; specification 44 §5.2, §5.3).

use alloc::format;
use core::fmt;

use serde::ser::{Serialize, SerializeStruct, Serializer};
use serde_json::json;
use trust_runtime_core::deployment::sha256;
use trust_runtime_core::native::image::{FileRecord, Image, Table};

use crate::live_values::var_requests::VariableQueuePort;
use crate::protocol::ControlResponse;

/// The reply's text without its files, `{"program":{"source_sha256":"<64 digits>","files":[]}}`:
/// 107 bytes.
const PROGRAM_BYTES: usize = 107;

/// One file's text without its label, `{"label":"","sha256":"<64 digits>"},`: 89 bytes.
const FILE_BYTES: usize = 89;

/// `program.sources`: `{program}`, which is `null` while the runtime holds no program. A file
/// table that cannot be read answers with that failure; a program's tables are checked when it
/// loads, so only a damaged image answers so.
pub(super) fn program_sources<Q: VariableQueuePort>(id: u64, host: &Q) -> ControlResponse {
    let mut response = None;
    host.with_program_image(&mut |image| response = Some(answer(id, image)));
    response.unwrap_or_else(|| ControlResponse::ok(id, json!({ "program": null })))
}

/// The reply for the program of `image`, written as text from its tables without building it
/// first, once the heap has shown room for it (specification 34 §7.4, "Reply refusals"): a chip
/// answers a program of many files within the heap it keeps beside the program.
fn answer(id: u64, image: &Image<'_>) -> ControlResponse {
    let files = match image.table::<FileRecord>() {
        Ok(files) => files,
        Err(error) => {
            return ControlResponse::error(id, format!("program sources unavailable: {error}"));
        }
    };
    let program = Program { image, files };
    ControlResponse::ok_serialized_within(id, &Reply { program: &program }, program.text_bytes())
}

/// `{program}`.
#[derive(serde::Serialize)]
struct Reply<'p, 'r, 'a> {
    program: &'p Program<'r, 'a>,
}

/// `{source_sha256, files}` of the program of `image`: the header's hash of the sources as written,
/// then each file of its `FILES` table in their order.
struct Program<'r, 'a> {
    image: &'r Image<'a>,
    files: Table<'a, FileRecord>,
}

impl Program<'_, '_> {
    /// The bytes of the reply's text at most, for which the heap is asked before it is written:
    /// the text without its files, and for each file its text with a SHA-256 and its label at twice
    /// its length, as a label of quotes or backslashes is escaped.
    fn text_bytes(&self) -> usize {
        self.files.iter().fold(PROGRAM_BYTES, |bytes, file| {
            let label = self.image.string(file.label).map_or(0, str::len);
            bytes
                .saturating_add(FILE_BYTES)
                .saturating_add(label.saturating_mul(2))
        })
    }
}

impl Serialize for Program<'_, '_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut program = serializer.serialize_struct("Program", 2)?;
        program.serialize_field("source_sha256", &Hex(self.image.header().source_hash))?;
        program.serialize_field("files", &Files(self))?;
        program.end()
    }
}

/// The program's files, each `{label, sha256}`: the SHA-256 of the text `SOURCE` holds for it, or
/// `null` for a file without one (specification 44 §5.3).
struct Files<'p, 'r, 'a>(&'p Program<'r, 'a>);

impl Serialize for Files<'_, '_, '_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Program { image, files } = self.0;
        serializer.collect_seq(files.iter().map(|file| {
            File {
                label: image.string(file.label),
                sha256: image
                    .source_text(&file)
                    .map(|text| Hex(sha256(text.as_bytes()))),
            }
        }))
    }
}

/// One file of the reply.
#[derive(serde::Serialize)]
struct File<'a> {
    label: Option<&'a str>,
    sha256: Option<Hex>,
}

/// A SHA-256 as 64 lower-case hexadecimal digits, written without a string of its own.
struct Hex([u8; 32]);

impl fmt::Display for Hex {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .try_for_each(|byte| write!(formatter, "{byte:02x}"))
    }
}

impl Serialize for Hex {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[cfg(test)]
mod contract_tests;
