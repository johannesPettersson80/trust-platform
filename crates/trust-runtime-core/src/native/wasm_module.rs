//! The checks of a program's WebAssembly module (specification 44 NX-18). The runtime of a
//! WebAssembly host runs them before the host instantiates a module: the module shares the
//! instance's memory and function table, so nothing of it may run, and no segment of it may be
//! written, before every check passed, as a candidate of an online change that writes outside its
//! own allocation would change the running program. The build runs the same checks on the module
//! it links (§4.4), so that an image the build accepts is never refused for its module.

use alloc::{format, string::String, vec, vec::Vec};

use wasmparser::{
    ConstExpr, DataKind, DataSectionReader, Dylink0Subsection, ElementItems, ElementKind,
    ElementSectionReader, ExportSectionReader, ExternalKind, KnownCustom, Operator, Parser,
    Payload, TypeRef, ValType,
};

/// What a module's `dylink.0` section asks for: its data and its own table entries, each with its
/// alignment in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// The bytes of its data.
    pub data: u32,
    /// The alignment of its data in bytes.
    pub alignment: u32,
    /// The slots of its own table entries.
    pub table: u32,
    /// The alignment of those slots.
    pub table_alignment: u32,
}

/// The imports a module may have: the instance's memory and function table, and the relocation
/// globals in the order the module imports them.
#[derive(Default)]
struct Imports {
    memory: bool,
    table: bool,
    stack: Option<u32>,
    data: Option<u32>,
    functions: Option<u32>,
    globals: u32,
}

impl Imports {
    fn add(&mut self, import: wasmparser::Import<'_>) -> Result<(), String> {
        match (import.module, import.name, import.ty) {
            ("env", "memory", TypeRef::Memory(memory))
                if !self.memory && !memory.memory64 && !memory.shared =>
            {
                self.memory = true;
            }
            ("env", "__indirect_function_table", TypeRef::Table(table))
                if !self.table && !table.table64 && table.element_type.is_func_ref() =>
            {
                self.table = true;
            }
            ("env", name, TypeRef::Global(global))
                if global.content_type == ValType::I32
                    && global.mutable == (name == "__stack_pointer") =>
            {
                let slot = match name {
                    "__stack_pointer" => &mut self.stack,
                    "__memory_base" => &mut self.data,
                    "__table_base" => &mut self.functions,
                    _ => return Err(format!("the module imports the global {name}")),
                };
                if slot.replace(self.globals).is_some() {
                    return Err(format!("the module imports the global {name} twice"));
                }
                self.globals += 1;
            }
            _ => {
                return Err(format!(
                    "the module imports {}.{}, which the runtime does not give",
                    import.module, import.name
                ));
            }
        }
        Ok(())
    }
}

/// Checks that an active segment of `len` items starts at the global `base`, the module's own
/// allocation, plus a constant, and ends inside the `capacity` the module declared.
fn check_segment(
    offset: &ConstExpr<'_>,
    base: Option<u32>,
    len: u32,
    capacity: u32,
) -> Result<(), String> {
    let mut operators = offset.get_operators_reader();
    let mut next = || operators.read().map_err(|error| error.to_string());
    if !matches!(next()?, Operator::GlobalGet { global_index } if Some(global_index) == base) {
        return Err(String::from(
            "a segment of the module does not start at the module's own base",
        ));
    }
    let offset = match next()? {
        Operator::End => 0,
        Operator::I32Const { value }
            if matches!(next()?, Operator::I32Add) && matches!(next()?, Operator::End) =>
        {
            u32::try_from(value)
                .map_err(|_| String::from("a segment of the module lies below its base"))?
        }
        _ => {
            return Err(String::from(
                "a segment of the module is placed by an expression the runtime does not take",
            ));
        }
    };
    if !operators.eof() || offset.checked_add(len).is_none_or(|end| end > capacity) {
        return Err(String::from(
            "a segment of the module lies outside the module's allocation",
        ));
    }
    Ok(())
}

fn read_layout(
    custom: &wasmparser::CustomSectionReader<'_>,
    layout: &mut Option<Layout>,
) -> Result<(), String> {
    let KnownCustom::Dylink0(reader) = custom.as_known() else {
        return Ok(());
    };
    for part in reader {
        if let Dylink0Subsection::MemInfo(info) = part.map_err(|error| error.to_string())? {
            if layout.is_some() {
                return Err(String::from("the module gives its layout twice"));
            }
            // `dylink.0` gives each alignment as a power of two.
            let alignment = |exponent: u32| {
                1_u32
                    .checked_shl(exponent)
                    .ok_or_else(|| String::from("the module's alignment is out of range"))
            };
            *layout = Some(Layout {
                data: info.memory_size,
                alignment: alignment(info.memory_alignment)?,
                table: info.table_size,
                table_alignment: alignment(info.table_alignment)?,
            });
        }
    }
    Ok(())
}

/// Checks that every data segment is placed in the instance's memory inside the module's own
/// allocation (rule 3).
fn check_data(
    section: DataSectionReader<'_>,
    imports: &Imports,
    layout: Option<&Layout>,
) -> Result<(), String> {
    let declared = layout.ok_or_else(|| String::from("the module has data but no layout"))?;
    for data in section {
        let data = data.map_err(|error| error.to_string())?;
        let DataKind::Active {
            memory_index: 0,
            offset_expr,
        } = data.kind
        else {
            return Err(String::from(
                "the module has data that is not placed in the instance's memory",
            ));
        };
        let len = u32::try_from(data.data.len()).map_err(|error| error.to_string())?;
        check_segment(&offset_expr, imports.data, len, declared.data)?;
    }
    Ok(())
}

/// Checks that every element segment is placed in the instance's table inside the module's own
/// slots (rule 3).
fn check_elements(
    section: ElementSectionReader<'_>,
    imports: &Imports,
    layout: Option<&Layout>,
) -> Result<(), String> {
    let declared =
        layout.ok_or_else(|| String::from("the module has table entries but no layout"))?;
    for element in section {
        let element = element.map_err(|error| error.to_string())?;
        let ElementKind::Active {
            table_index: None | Some(0),
            offset_expr,
        } = element.kind
        else {
            return Err(String::from(
                "the module has table entries that are not placed in the instance's table",
            ));
        };
        let len = match element.items {
            ElementItems::Functions(items) => items.count(),
            ElementItems::Expressions(_, items) => items.count(),
        };
        check_segment(&offset_expr, imports.functions, len, declared.table)?;
    }
    Ok(())
}

/// Marks in `exported` each entry the module exports, each once and each a function whose type
/// `functions` says is an entry's (rule 4).
fn check_exports(
    section: ExportSectionReader<'_>,
    functions: &[bool],
    exported: &mut [bool],
) -> Result<(), String> {
    for export in section {
        let export = export.map_err(|error| error.to_string())?;
        // Code that a dynamic loader runs after it instantiates a module: no host runs it, so data
        // that needs relocating, or constructors, would be left undone (rule 2).
        if matches!(
            export.name,
            "__wasm_apply_data_relocs" | "__wasm_call_ctors"
        ) {
            return Err(format!(
                "the module exports {}, which no host runs",
                export.name
            ));
        }
        // An entry is `trust_entry_` and a number; the build's other symbols (`trust_entry_p0`,
        // `trust_entry_cold` and the rest) are exported beside the entries, and nothing binds them.
        let Some(number) = export.name.strip_prefix("trust_entry_").filter(|number| {
            !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
        }) else {
            continue;
        };
        let index = number
            .parse::<usize>()
            .ok()
            .filter(|index| *number == index.to_string())
            .ok_or_else(|| format!("the module exports {}", export.name))?;
        let seen = exported.get_mut(index).ok_or_else(|| {
            format!(
                "the module exports {}, beyond the image's entries",
                export.name
            )
        })?;
        let function = usize::try_from(export.index).ok();
        if *seen
            || export.kind != ExternalKind::Func
            || function.and_then(|function| functions.get(function)) != Some(&true)
        {
            return Err(format!(
                "the module's {} is not one function of type (i32) -> i32",
                export.name
            ));
        }
        *seen = true;
    }
    Ok(())
}

/// Checks `bytes`, the module of an image with `count` entries, by specification 44 NX-18's four
/// rules, and returns the layout it asks for.
///
/// # Errors
///
/// The first rule the module breaks.
pub fn inspect(bytes: &[u8], count: u32) -> Result<Layout, String> {
    let mut imports = Imports::default();
    let mut layout = None;
    // Whether each type, and then each function by its type, is an entry's `(i32) -> i32`.
    let mut types = Vec::new();
    let mut functions = Vec::new();
    let mut exported = vec![false; usize::try_from(count).map_err(|error| error.to_string())?];
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.map_err(|error| error.to_string())? {
            Payload::CustomSection(custom) => read_layout(&custom, &mut layout)?,
            Payload::TypeSection(section) => {
                for ty in section.into_iter_err_on_gc_types() {
                    let ty = ty.map_err(|error| error.to_string())?;
                    types.push(ty.params() == [ValType::I32] && ty.results() == [ValType::I32]);
                }
            }
            Payload::ImportSection(section) => {
                for import in section {
                    imports.add(import.map_err(|error| error.to_string())?)?;
                }
            }
            Payload::FunctionSection(section) => {
                for ty in section {
                    let ty = usize::try_from(ty.map_err(|error| error.to_string())?)
                        .map_err(|error| error.to_string())?;
                    let entry = *types
                        .get(ty)
                        .ok_or_else(|| String::from("a function of the module has no type"))?;
                    functions.push(entry);
                }
            }
            Payload::DataSection(section) => check_data(section, &imports, layout.as_ref())?,
            Payload::ElementSection(section) => {
                check_elements(section, &imports, layout.as_ref())?;
            }
            Payload::StartSection { .. } | Payload::MemorySection(_) | Payload::TableSection(_) => {
                return Err(String::from(
                    "the module has a start function, or a memory or table of its own",
                ));
            }
            Payload::ExportSection(section) => check_exports(section, &functions, &mut exported)?,
            _ => {}
        }
    }
    if !imports.memory {
        return Err(String::from(
            "the module does not import the instance's memory",
        ));
    }
    if let Some(missing) = exported.iter().position(|seen| !seen) {
        return Err(format!("the module does not export trust_entry_{missing}"));
    }
    layout.ok_or_else(|| String::from("the module gives no layout"))
}

#[cfg(test)]
mod tests;
