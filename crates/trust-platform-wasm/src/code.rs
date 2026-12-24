//! A program's module, bound by the host in the instance's memory and function table (specification
//! 44 NX-18): the memory the instance keeps for the module's data and stack, and its entries' table
//! slots, which live exactly as long as the program.

use trust_plc_abi::kernel::{Entry, LibEntry};
use trust_runtime_core::native::image::{EntryRecord, Image, SectionId};
use trust_runtime_core::native::program::ModuleCode;
use trust_runtime_core::native::wasm_module::inspect;

use crate::abi;
use crate::placement::{placement, region_bytes};

/// A bound module: the first table slot of its entries, their count, and the memory of its data and
/// stack.
pub struct Code {
    first: u32,
    count: u32,
    _memory: Vec<u8>,
}

impl Code {
    /// Checks the module of `image` (specification 44 NX-18), keeps memory for its data and a stack
    /// of `stack` bytes, and has the host bind it.
    ///
    /// # Errors
    ///
    /// The check the module fails, memory the instance cannot take, or a host that did not bind
    /// the module.
    pub fn bind(image: &Image<'_>, stack: usize) -> Result<Self, String> {
        let module = image.section_bytes(SectionId::Code);
        let count = image
            .table::<EntryRecord>()
            .map_err(|error| error.to_string())?
            .len();
        let layout = inspect(module, count)?;
        let bytes = region_bytes(&layout, stack)
            .ok_or_else(|| String::from("the module's data and stack exceed the memory"))?;
        let mut memory = Vec::new();
        memory.try_reserve_exact(bytes).map_err(|_| {
            format!("the instance has no {bytes} bytes for the module's data and stack")
        })?;
        memory.resize(bytes, 0);
        let placed = placement(memory.as_ptr().addr(), &layout, stack)
            .ok_or_else(|| String::from("the module's data and stack exceed the memory"))?;
        let first = abi::bind_module(
            module,
            placed.data,
            placed.stack_top,
            layout.table,
            layout.table_alignment,
            count,
        );
        if first == 0 {
            return Err(String::from("the host did not bind the program's module"));
        }
        if first.checked_add(count).is_none() {
            abi::unbind_module(first);
            return Err(String::from(
                "the host bound the program's module past the end of the table",
            ));
        }
        Ok(Self {
            first,
            count,
            _memory: memory,
        })
    }
}

/// The host releases the module and its slots once the program, and every entry of it, is dropped.
impl Drop for Code {
    fn drop(&mut self) {
        abi::unbind_module(self.first);
    }
}

/// Entry `offset` is the one in slot `first + offset` (specification 44 NX-18).
impl ModuleCode for Code {
    fn entry(&self, offset: u32) -> Option<Entry> {
        (offset < self.count).then(|| abi::table_entry(self.first + offset))
    }

    fn library_entry(&self, offset: u32) -> Option<LibEntry> {
        (offset < self.count).then(|| abi::library_table_entry(self.first + offset))
    }
}
