//! Where the project's declarations put its variables (IEC 61131-3 §6.5.5; specification 03 §5,
//! "Symbolic Mapping with AT"): each variable that is declared `AT` an address, in every instance and
//! every variable of the type that declares it, wherever that lies; each `VAR_CONFIG` entry; and each
//! input and output that the configuration connects to an address. They are in the order of the
//! declarations, in which the starting values of overlapping ones count (specification 44 §5.6, §7.7).

use smol_str::SmolStr;

use super::model::{program_variables, Global, ProgramInstance, ProgramType};
use super::types::{elements, Kind, Ty, Types};
use super::NativeError;
use crate::harness::{AccessPart, AccessPath, ConfigModel, ConnectionEnd};
use crate::io::IoAddress;
use trust_runtime_core::memory::IoArea;

/// A variable of an area, or an element or a member of one.
#[derive(Clone, Debug)]
pub(super) struct Part {
    /// The path of the variable's symbol: a global's name, or the program instance first.
    pub(super) symbol: Vec<SmolStr>,
    /// Where the part begins in the variable, and its type.
    pub(super) offset: u32,
    pub(super) ty: Ty,
    /// Its full name, with its members and indices: `Main.Lamps[2].Lit`.
    pub(super) name: String,
}

impl Part {
    fn variable(symbol: Vec<SmolStr>, ty: Ty) -> Self {
        Self {
            name: symbol.join("."),
            symbol,
            offset: 0,
            ty,
        }
    }

    /// Its member `name` of type `ty` at `offset` in it.
    fn member(&self, name: &str, offset: u32, ty: Ty) -> Self {
        Self {
            symbol: self.symbol.clone(),
            offset: self.offset.saturating_add(offset),
            ty,
            name: format!("{}.{name}", self.name),
        }
    }

    /// Its element at `position` in row-major order, of type `elem` and `size` bytes, in an array of
    /// the dimensions `dims`.
    fn element(&self, dims: &[(i64, i64)], position: u32, elem: Ty, size: u32) -> Self {
        let index = super::init::subscripts(dims, position as usize);
        Self {
            symbol: self.symbol.clone(),
            offset: self.offset.saturating_add(position.saturating_mul(size)),
            ty: elem,
            name: format!("{}{index}", self.name),
        }
    }

    /// Whether `other` is the same variable or the same part of it.
    fn same(&self, other: &Self) -> bool {
        self.offset == other.offset && self.ty == other.ty && self.shares_holder(other)
    }

    /// Whether one variable of an area holds this part and `other`.
    pub(super) fn shares_holder(&self, other: &Self) -> bool {
        self.symbol.len() == other.symbol.len()
            && self
                .symbol
                .iter()
                .zip(&other.symbol)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
    }
}

/// A part of the program's variables and the address that a declaration gives it.
pub(super) struct Located {
    pub(super) part: Part,
    pub(super) address: IoAddress,
}

/// The variables of a program, which its areas hold.
#[derive(Clone, Copy)]
pub(super) struct Variables<'m, 'a> {
    pub(super) types: &'m Types<'a>,
    pub(super) globals: &'m [Global<'a>],
    pub(super) instances: &'m [ProgramInstance],
    pub(super) program_types: &'m [ProgramType<'a>],
}

/// What the walk over the variables finds.
#[derive(Default)]
struct Found {
    located: Vec<Located>,
    /// The parts at an incomplete address (`AT %Q*`), each with its area.
    incomplete: Vec<(Part, IoArea)>,
}

impl Variables<'_, '_> {
    /// Every part that a declaration of the program or of `configuration` puts at an address.
    ///
    /// # Errors
    ///
    /// [`NativeError`] for an incomplete address that no `VAR_CONFIG` entry completes, or one of
    /// another area, for an entry or a connection that names no variable, and for a connection that the
    /// address does not take.
    pub(super) fn located(self, configuration: &ConfigModel) -> Result<Vec<Located>, NativeError> {
        let mut found = Found::default();
        for global in self.globals {
            let variable = Part::variable(vec![global.name.clone()], global.ty);
            self.find(variable, global.address.as_ref(), &mut found);
        }
        let mut located = std::mem::take(&mut found.located);
        for instance in self.instances {
            let program = &self.program_types[instance.program];
            for (name, declared) in program_variables(program.def) {
                if let Some((member, _)) = program.member(&name) {
                    let symbol = vec![instance.name.clone(), member.name.clone()];
                    let variable = Part::variable(symbol, member.ty);
                    self.find(variable, declared.address.as_ref(), &mut found);
                }
            }
        }
        let entries = self.entries(configuration, &found.incomplete)?;
        complete(&found.incomplete, &entries)?;
        let connected = self.connected(&entries)?;
        located.extend(entries);
        located.extend(found.located);
        located.extend(connected);
        Ok(located)
    }

    /// Adds to `found` the part `part`, declared `AT` `address`, and each part of it that its type
    /// declares at one.
    fn find(self, part: Part, address: Option<&IoAddress>, found: &mut Found) {
        match address {
            Some(address) if address.wildcard => {
                found.incomplete.push((part.clone(), address.area));
            }
            Some(address) => found.located.push(Located {
                part: part.clone(),
                address: address.clone(),
            }),
            None => {}
        }
        if !self.types.holds_address(part.ty) {
            return;
        }
        match &self.types.info(part.ty).kind {
            Kind::Array { elem, dims } => {
                let size = self.types.info(*elem).size;
                for position in 0..elements(dims) {
                    let element = part.element(dims, position, *elem, size);
                    self.find(element, None, found);
                }
            }
            Kind::Struct { members } | Kind::Fb { members, .. } => {
                for (index, member) in members.iter().enumerate() {
                    let declared = self.types.member_address(part.ty, index);
                    let member = part.member(&member.name, member.offset, member.ty);
                    self.find(member, declared, found);
                }
            }
            _ => {}
        }
    }

    /// The `VAR_CONFIG` entries of `configuration` that give an address. `incomplete` are the parts at
    /// incomplete ones.
    fn entries(
        self,
        configuration: &ConfigModel,
        incomplete: &[(Part, IoArea)],
    ) -> Result<Vec<Located>, NativeError> {
        let mut entries = Vec::new();
        for init in &configuration.config_inits {
            let Some(address) = init.address.clone() else {
                continue;
            };
            let AccessPath::Parts(path) = &init.path else {
                return Err(NativeError::unsupported("a VAR_CONFIG direct path".into()));
            };
            let part = match self.named_alone(path, incomplete)? {
                Some(part) => part,
                None => self.part(path)?,
            };
            entries.push(Located { part, address });
        }
        Ok(entries)
    }

    /// The program instance's variable that an entry names by the variable's name alone, no global's:
    /// `out AT %QX0.1` gives `P1.out` its address when no other program instance declares an `out` at
    /// an incomplete location (specification 03 §2).
    fn named_alone(
        self,
        path: &[AccessPart],
        incomplete: &[(Part, IoArea)],
    ) -> Result<Option<Part>, NativeError> {
        let [AccessPart::Name(name)] = path else {
            return Ok(None);
        };
        let is_named = |other: &SmolStr| other.eq_ignore_ascii_case(name);
        if self.globals.iter().any(|global| is_named(&global.name)) {
            return Ok(None);
        }
        let mut named = incomplete.iter().map(|(part, _)| part).filter(|part| {
            matches!(part.symbol.as_slice(), [_, own] if is_named(own))
                && part.name == part.symbol.join(".")
        });
        match (named.next(), named.next()) {
            (Some(_), Some(_)) => Err(NativeError::Compile(format!(
                "VAR_CONFIG {name} names an incomplete location of several program instances"
            ))),
            (part, _) => Ok(part.cloned()),
        }
    }

    /// The part that the path `path` of a `VAR_CONFIG` entry names: a program instance's variable or a
    /// global, then its members and its elements (IEC §6.8.1).
    ///
    /// # Errors
    ///
    /// [`NativeError`] for a path that names no variable, an element outside its array, and a partial
    /// access.
    pub(super) fn part(self, path: &[AccessPart]) -> Result<Part, NativeError> {
        let names_none =
            |path: &str| NativeError::Compile(format!("VAR_CONFIG {path} names no variable"));
        let Some(AccessPart::Name(first)) = path.first() else {
            return Err(NativeError::unsupported(
                "a VAR_CONFIG path of no name".into(),
            ));
        };
        let is_first = |name: &SmolStr| name.eq_ignore_ascii_case(first);
        let instance = self.instances.iter().find(|known| is_first(&known.name));
        let (mut part, rest) = if let Some(instance) = instance {
            let Some(AccessPart::Name(variable)) = path.get(1) else {
                return Err(names_none(first));
            };
            let Some((member, _)) = self.program_types[instance.program].member(variable) else {
                return Err(names_none(&format!("{first}.{variable}")));
            };
            let symbol = vec![instance.name.clone(), member.name.clone()];
            (Part::variable(symbol, member.ty), &path[2..])
        } else if let Some(global) = self.globals.iter().find(|known| is_first(&known.name)) {
            let symbol = vec![global.name.clone()];
            (Part::variable(symbol, global.ty), &path[1..])
        } else {
            return Err(names_none(first));
        };
        for step in rest {
            let info = self.types.info(part.ty);
            part = match step {
                AccessPart::Name(name) => {
                    let Some(member) = info.member(name) else {
                        return Err(names_none(&format!("{}.{name}", part.name)));
                    };
                    part.member(&member.name, member.offset, member.ty)
                }
                AccessPart::Index(indexes) => {
                    let element = format!("{}{indexes:?}", part.name);
                    let Kind::Array { elem, dims } = &info.kind else {
                        return Err(names_none(&element));
                    };
                    if indexes.len() != dims.len() {
                        return Err(names_none(&element));
                    }
                    let mut position = 0u32;
                    for ((lower, upper), index) in dims.iter().zip(indexes) {
                        if index < lower || index > upper {
                            return Err(NativeError::Compile(format!(
                                "VAR_CONFIG {element} lies outside its array"
                            )));
                        }
                        let length = u32::try_from(upper - lower + 1).unwrap_or(0);
                        let index = u32::try_from(index - lower).unwrap_or(0);
                        position = position.saturating_mul(length).saturating_add(index);
                    }
                    part.element(dims, position, *elem, self.types.info(*elem).size)
                }
                AccessPart::Partial(_) => {
                    return Err(NativeError::unsupported(format!(
                        "a partial access of {} in VAR_CONFIG",
                        part.name
                    )));
                }
            };
        }
        Ok(part)
    }

    /// The inputs and outputs that the configuration connects to a directly represented variable, each
    /// lying there for its instance as `VAR_CONFIG` locates a variable: the scan samples the input and
    /// publishes the output (IEC §6.8.2, Table 62 8a, 9a). An input reads an input or a marker address,
    /// an output writes an output or a marker address. `entries` are the `VAR_CONFIG` entries.
    fn connected(self, entries: &[Located]) -> Result<Vec<Located>, NativeError> {
        let mut connected: Vec<Located> = Vec::new();
        for instance in self.instances {
            let program = &self.program_types[instance.program];
            for connection in &instance.connections {
                let ConnectionEnd::Address { address, text } = &connection.end else {
                    continue;
                };
                let refused = |why: &str| {
                    NativeError::Compile(format!(
                        "{}.{} is connected to {text}{why}",
                        instance.name, connection.parameter
                    ))
                };
                let is_parameter =
                    |name: &SmolStr| name.eq_ignore_ascii_case(&connection.parameter);
                let declared = program.def.vars.iter().find(|var| is_parameter(&var.name));
                let member = program.member(&connection.parameter);
                let (Some(declared), Some((member, _))) = (declared, member) else {
                    return Err(NativeError::Compile(format!(
                        "the program {} of instance {} has no input or output {}",
                        program.def.name, instance.name, connection.parameter
                    )));
                };
                if declared.address.is_some() {
                    return Err(refused(" and declared at an address"));
                }
                let (allowed, what) = if connection.output {
                    (
                        IoArea::Output,
                        ": an output writes an output or a marker address",
                    )
                } else {
                    (
                        IoArea::Input,
                        ": an input reads an input or a marker address",
                    )
                };
                if address.area != allowed && address.area != IoArea::Memory {
                    return Err(refused(&format!("{what} (IEC 61131-3 Table 62 8a, 9a)")));
                }
                let symbol = vec![instance.name.clone(), member.name.clone()];
                let part = Part::variable(symbol, member.ty);
                let mut located = entries.iter().chain(&connected);
                if located.any(|located| located.part.same(&part)) {
                    return Err(refused(" and located by VAR_CONFIG"));
                }
                connected.push(Located {
                    part,
                    address: address.clone(),
                });
            }
        }
        Ok(connected)
    }
}

impl Types<'_> {
    /// Notes `addresses`, those of the members of `ty` in member order, when a value of `ty` holds a
    /// variable at an address: a member with one, or one whose type holds one.
    pub(super) fn note_addresses(&mut self, ty: Ty, addresses: Vec<Option<IoAddress>>) {
        let holds = match &self.info(ty).kind {
            Kind::Array { elem, .. } => self.holds_address(*elem),
            Kind::Struct { members } | Kind::Fb { members, .. } => {
                members.iter().any(|member| self.holds_address(member.ty))
            }
            _ => false,
        };
        if holds || addresses.iter().any(Option::is_some) {
            self.addresses.insert(ty, addresses);
        }
    }

    /// Whether a value of `ty` holds a variable that its type declares `AT` an address.
    pub(super) fn holds_address(&self, ty: Ty) -> bool {
        self.addresses.contains_key(&ty)
    }

    /// The address that the member `index` of `ty` is declared `AT`.
    pub(super) fn member_address(&self, ty: Ty, index: usize) -> Option<&IoAddress> {
        self.addresses.get(&ty)?.get(index)?.as_ref()
    }
}

/// The address of a process image that the component `component` of the structure or union `owner` is
/// declared `AT`, its text `address`; `None` for a relative one (`%X3.1`, IEC §6.4.4.7).
pub(super) fn image_address(
    owner: &str,
    component: &str,
    address: Option<&str>,
) -> Result<Option<IoAddress>, NativeError> {
    let Some(address) = address.map(str::trim) else {
        return Ok(None);
    };
    let area = address.as_bytes().get(1).map(u8::to_ascii_uppercase);
    if !matches!(area, Some(b'I' | b'Q' | b'M')) {
        return Ok(None);
    }
    IoAddress::parse(address).map(Some).map_err(|error| {
        NativeError::Compile(format!(
            "the address {address} of {owner}.{component}: {error}"
        ))
    })
}

/// Checks that an entry of `entries` completes each part of `incomplete`. The asterisk stands for the
/// size and the address only: the entry keeps the declared area (IEC §6.5.5.4; specification 03 §5).
fn complete(incomplete: &[(Part, IoArea)], entries: &[Located]) -> Result<(), NativeError> {
    for (part, area) in incomplete {
        match entries.iter().find(|entry| entry.part.same(part)) {
            None => {
                return Err(NativeError::Compile(format!(
                    "{} lies at an incomplete location that no VAR_CONFIG completes",
                    part.name
                )));
            }
            Some(entry) if entry.address.area != *area => {
                let prefix = match area {
                    IoArea::Input => "%I",
                    IoArea::Output => "%Q",
                    IoArea::Memory => "%M",
                };
                return Err(NativeError::Compile(format!(
                    "VAR_CONFIG completes {}, declared at {prefix}*, with an address of another area",
                    part.name
                )));
            }
            Some(_) => {}
        }
    }
    Ok(())
}
