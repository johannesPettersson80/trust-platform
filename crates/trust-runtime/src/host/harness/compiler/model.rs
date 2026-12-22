use indexmap::IndexMap;
use smol_str::SmolStr;

use crate::debug::SourceLocation;
use crate::io::IoAddress;
use crate::memory::IoArea;
use crate::program_model::Expr;
use crate::program_model::VarDef;
use crate::task::ProgramDef;
use crate::value::{DateTimeProfile, Value};
use trust_hir::db::{FileId, SemanticDatabase};
use trust_hir::types::TypeRegistry;
use trust_hir::{Dialect, Type, TypeId};

use super::super::initializer::{coerce_evaluated_initializer_value, stored_by_bits};
use super::super::types::CompileError;
use super::super::util::collect_using_directives;
use super::name_scopes::NameScopes;
use trust_syntax::syntax::SyntaxNode;

#[derive(Clone, Default)]
pub(crate) struct CompileTimeConsts {
    global_values: IndexMap<SmolStr, Value>,
    /// The global constants with an initial value, by their key, each with the name that declares
    /// it: its namespaces' names and its own, as written there.
    global_reserved: IndexMap<SmolStr, SmolStr>,
    local_values: IndexMap<SmolStr, Value>,
    /// The constants with an initial value that the POU declares, by their key, each with its name
    /// as declared.
    local_reserved: IndexMap<SmolStr, SmolStr>,
    /// Declared initial values of plain (non-constant) variables
    /// (docs/IEC_DEVIATIONS.md DEV-033). Never consulted by ordinary
    /// compile-time-constant evaluation; only declaration-size lowering
    /// builds the size-evaluation view that merges them in.
    declared_sizes: IndexMap<SmolStr, Value>,
}

impl CompileTimeConsts {
    fn key(name: &str) -> SmolStr {
        SmolStr::new(name.to_ascii_uppercase())
    }

    pub(crate) fn reserve_global(&mut self, name: &str) {
        self.global_reserved
            .insert(Self::key(name), SmolStr::new(name));
    }

    pub(crate) fn reserve_local(&mut self, name: &str) {
        self.local_reserved
            .insert(Self::key(name), SmolStr::new(name));
    }

    pub(crate) fn insert_global(&mut self, name: &str, value: Value) {
        self.global_values.insert(Self::key(name), value);
    }

    pub(crate) fn insert_local(&mut self, name: &str, value: Value) {
        self.local_values.insert(Self::key(name), value);
    }

    pub(crate) fn insert_declared_size(&mut self, name: &str, value: Value) {
        self.declared_sizes.insert(Self::key(name), value);
    }

    /// Whether the size-evaluation view can resolve anything the strict set
    /// cannot: it adds the declared initial values of plain variables
    /// (DEV-033), so a project without them keeps the strict error without
    /// building a view. Dotted references take the same unique-leaf
    /// tolerance in both.
    pub(crate) fn size_fallback_applicable(&self) -> bool {
        !self.declared_sizes.is_empty()
    }

    pub(crate) fn absorb_declared_sizes(&mut self, declared: Self) {
        for (name, value) in declared.declared_sizes {
            self.declared_sizes.insert(name, value);
        }
    }

    /// The view declaration-size lowering evaluates against: true constants
    /// plus the declared initial values of plain variables (DEV-033).
    pub(crate) fn size_evaluation_view(&self) -> Self {
        let mut view = self.clone();
        view.global_values.extend(self.declared_sizes.clone());
        view
    }

    fn lookup(&self, name: &str, using: &[SmolStr]) -> Option<Value> {
        let key = Self::key(name);
        if self.local_reserved.contains_key(&key) {
            return self.local_values.get(&key).cloned();
        }
        if name.contains('.') {
            return self
                .global_values
                .get(&key)
                .cloned()
                .or_else(|| self.lookup_unique_leaf(&key));
        }
        for namespace in using {
            let qualified = Self::key(&format!("{namespace}.{name}"));
            if self.global_reserved.contains_key(&qualified) {
                return self.global_values.get(&qualified).cloned();
            }
        }
        self.global_values.get(&key).cloned()
    }

    /// The name that declares the constant with an initial value that `name` names, found in the
    /// order in which [`Self::lookup`] finds a value: the POU's own constant, a name with its
    /// namespaces, a namespace of `using` (the namespaces around the POU, then its `USING`
    /// directives), a global; letter case does not count (IEC 61131-3 §6.1.2, §6.9.3, §6.9.4).
    /// `None` where `name` names none.
    fn declared_name(&self, name: &str, using: &[SmolStr]) -> Option<SmolStr> {
        let key = Self::key(name);
        if let Some(declared) = self.local_reserved.get(&key) {
            return Some(declared.clone());
        }
        if name.contains('.') {
            return self.global_reserved.get(&key).cloned();
        }
        using
            .iter()
            .find_map(|namespace| {
                self.global_reserved
                    .get(&Self::key(&format!("{namespace}.{name}")))
                    .cloned()
            })
            .or_else(|| self.global_reserved.get(&key).cloned())
    }

    /// The unique-leaf tolerance for dotted references (IEC_DEVIATIONS
    /// DEV-042 and 2026-10-25), one rule for ordinary constant evaluation and
    /// the size view: a reference naming a container level that a library
    /// stub flattened away (`LogParameter.MAX_LOG_MSG_LEN` over
    /// namespace-level constants, or the fully qualified
    /// `WagoTypesLog.LogParameter.MAX_LOG_MSG_LEN`) resolves when exactly one
    /// entry carries its last segment: a registered constant, and in the size
    /// view also a declared size. Bare names never fall back, so an
    /// unimported namespace's operand stays unimported, and an ambiguous leaf
    /// stays unresolved.
    fn lookup_unique_leaf(&self, key: &SmolStr) -> Option<Value> {
        let (_, leaf) = key.rsplit_once('.')?;
        let mut matches = self.global_values.iter().filter(|(registered, _)| {
            registered
                .rsplit_once('.')
                .map_or(registered.as_str(), |(_, own)| own)
                == leaf
        });
        let (_, value) = matches.next()?;
        matches.next().is_none().then(|| value.clone())
    }
}

pub(crate) struct LoweredProgram {
    pub(crate) program: ProgramDef,
    pub(crate) globals: Vec<GlobalInit>,
    pub(crate) access: Vec<AccessDecl>,
}

pub(crate) struct ProgramVars {
    pub(crate) globals: Vec<GlobalInit>,
    pub(crate) vars: Vec<VarDef>,
    pub(crate) temps: Vec<VarDef>,
}

pub(crate) struct ConfigModel {
    /// The `CONFIGURATION`'s name; `None` for a project that declares none.
    pub(crate) name: Option<SmolStr>,
    pub(crate) resource_name: Option<SmolStr>,
    pub(crate) globals: Vec<GlobalInit>,
    pub(crate) tasks: Vec<crate::task::TaskConfig>,
    pub(crate) programs: Vec<ProgramInstanceConfig>,
    pub(crate) using: Vec<SmolStr>,
    pub(crate) access: Vec<AccessDecl>,
    pub(crate) config_inits: Vec<ConfigInit>,
}

pub(crate) struct ProgramInstanceConfig {
    pub(crate) name: SmolStr,
    pub(crate) type_name: SmolStr,
    pub(crate) task: Option<SmolStr>,
    pub(crate) retain: Option<crate::RetainPolicy>,
    pub(crate) fb_tasks: Vec<FbTaskBinding>,
    /// The connections of the instance's inputs and outputs (IEC 61131-3 §6.8.2, Table 62 8a, 8b,
    /// 9a, 9b).
    pub(crate) connections: Vec<ProgramConnection>,
}

/// A connection of a program instance's input or output in its configuration (IEC 61131-3 §6.8.2,
/// Table 62 8a, 8b, 9a, 9b): `x1 := %IX1.1`, `x2 := w`, `out1 => w`.
#[derive(Debug, Clone)]
pub(crate) struct ProgramConnection {
    /// The program's input, connected with `:=`, or output, connected with `=>`.
    pub(crate) parameter: SmolStr,
    /// Whether the connection is of an output.
    pub(crate) output: bool,
    /// What the input reads or the output writes.
    pub(crate) end: ConnectionEnd,
}

/// The other end of a program connection.
#[derive(Debug, Clone)]
pub(crate) enum ConnectionEnd {
    /// A directly represented variable, with its text as written.
    Address { address: IoAddress, text: SmolStr },
    /// A global variable or an element of one, by its name, its members and constant indices; a
    /// name alone may also be a value of the parameter's enumeration.
    Global(Vec<AccessPart>),
    /// A constant.
    Constant(Expr),
}

#[derive(Debug, Clone)]
pub(crate) struct FbTaskBinding {
    pub(crate) path: AccessPath,
    pub(crate) task: SmolStr,
}

#[derive(Debug, Clone)]
pub(crate) enum AccessPath {
    Direct { address: IoAddress, text: SmolStr },
    Parts(Vec<AccessPart>),
}

#[derive(Debug, Clone)]
pub(crate) enum AccessPart {
    Name(SmolStr),
    Index(Vec<i64>),
    Partial(crate::value::PartialAccess),
}

#[derive(Debug, Clone)]
pub(crate) struct AccessDecl {
    pub(crate) name: SmolStr,
    pub(crate) path: AccessPath,
    pub(crate) writable: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct ConfigInit {
    /// Original declaration/binding label for hosted I/O presentation only.
    pub(crate) path: AccessPath,
    pub(crate) address: Option<IoAddress>,
    pub(crate) type_id: TypeId,
    pub(crate) initializer: Option<Expr>,
}

#[derive(Debug, Clone)]
pub(crate) enum ResolvedAccess {
    Direct(IoAddress),
    Variable {
        reference: crate::value::ValueRef,
        partial: Option<crate::value::PartialAccess>,
        /// The same place by the names of the program's symbols, as a compiled program reaches it.
        symbol: AccessSymbol,
    },
}

/// A place of the program by the names of its symbols (specification 44 §5.7): the variable the
/// path's names reach, and the path into that variable's value; `None` for a place within a
/// function block instance that an array or a structure holds, which no symbol names.
pub(crate) type AccessSymbol = Option<(SmolStr, Vec<crate::value::RefSegment>)>;

/// A `VAR_ACCESS` declaration as the test harness reads and writes it (specification 10 §4.1.2):
/// its name, the place it names by the program's symbols, its partial selection and whether it
/// takes writes.
#[derive(Debug, Clone)]
pub(crate) struct NamedAccess {
    pub(crate) name: SmolStr,
    pub(crate) symbol: AccessSymbol,
    pub(crate) partial: Option<crate::value::PartialAccess>,
    pub(crate) writable: bool,
}

#[derive(Clone)]
pub(crate) struct GlobalInit {
    pub(crate) name: SmolStr,
    pub(crate) type_id: TypeId,
    pub(crate) initializer: Option<Expr>,
    pub(crate) retain: crate::RetainPolicy,
    pub(crate) address: Option<SmolStr>,
    /// Declared in a `VAR_GLOBAL CONSTANT` block.
    pub(crate) constant: bool,
    /// The `FB_init` arguments of an instance's declaration (specification 10 §4.8).
    pub(crate) init_args: Vec<crate::program_model::InitArg>,
    /// `{attribute 'noinit'}` on the line above its declaration (specification 10 §4.8).
    pub(crate) noinit: bool,
    /// `{attribute 'hide'}` on the line above its declaration (specification 10 §4.8).
    pub(crate) hidden: bool,
    /// `{attribute 'no-exit'}` on the line above its declaration (specification 10 §4.8).
    pub(crate) no_exit: bool,
}

#[derive(Clone)]
pub(crate) struct WildcardRequirement {
    pub(crate) name: SmolStr,
    pub(crate) reference: crate::value::ValueRef,
    pub(crate) area: IoArea,
}

pub(crate) struct LoweringContext<'a> {
    pub(crate) registry: &'a mut trust_hir::types::TypeRegistry,
    pub(crate) profile: DateTimeProfile,
    pub(crate) using: Vec<SmolStr>,
    /// The scopes in which a one-part type name is looked up (specification 04 §9, rule 5).
    pub(crate) scopes: NameScopes,
    pub(crate) file_id: u32,
    pub(crate) semantic_db: Option<&'a dyn SemanticDatabase>,
    pub(crate) semantic_file_id: Option<FileId>,
    pub(crate) statement_locations: &'a mut Vec<SourceLocation>,
    pub(crate) compile_time_consts: CompileTimeConsts,
    /// Whether the POUs' statements are lowered. The compiled-program build reads only the
    /// declarations and generates the statements from the syntax tree (specification 44 §3).
    pub(crate) lower_bodies: bool,
}

pub(crate) struct LoweringInputs<'a> {
    pub(crate) profile: DateTimeProfile,
    pub(crate) file_id: u32,
    pub(crate) semantic_db: Option<&'a dyn SemanticDatabase>,
    pub(crate) semantic_file_id: Option<FileId>,
    pub(crate) statement_locations: &'a mut Vec<SourceLocation>,
    pub(crate) compile_time_consts: CompileTimeConsts,
    pub(crate) lower_bodies: bool,
}

impl<'a> LoweringInputs<'a> {
    pub(crate) fn new(
        profile: DateTimeProfile,
        file_id: u32,
        semantic_db: Option<&'a dyn SemanticDatabase>,
        semantic_file_id: Option<FileId>,
        statement_locations: &'a mut Vec<SourceLocation>,
        compile_time_consts: CompileTimeConsts,
    ) -> Self {
        Self {
            profile,
            file_id,
            semantic_db,
            semantic_file_id,
            statement_locations,
            compile_time_consts,
            lower_bodies: true,
        }
    }

    /// The context in which the declarations under `node` are lowered.
    pub(crate) fn context<'b>(
        &'b mut self,
        registry: &'b mut trust_hir::types::TypeRegistry,
        node: &SyntaxNode,
    ) -> LoweringContext<'b> {
        LoweringContext {
            registry,
            profile: self.profile,
            using: collect_using_directives(node),
            scopes: NameScopes::around(node),
            file_id: self.file_id,
            semantic_db: self.semantic_db,
            semantic_file_id: self.semantic_file_id,
            statement_locations: &mut *self.statement_locations,
            compile_time_consts: self.compile_time_consts.clone(),
            lower_bodies: self.lower_bodies,
        }
    }
}

impl LoweringContext<'_> {
    pub(crate) fn lookup_compile_time_const(&self, name: &str) -> Option<Value> {
        self.compile_time_consts.lookup(name, &self.using)
    }

    /// The name that declares the constant that `name`, written in this POU, names: the starting
    /// memory keeps a constant that has no value at compile time, a structure's (specification 03
    /// §3), by that name (specification 44 §6.7), and `name` may leave out its namespace or spell
    /// its letters otherwise. `None` where `name` names no constant with an initial value.
    pub(crate) fn constant_declared_name(&self, name: &str) -> Option<SmolStr> {
        self.compile_time_consts.declared_name(name, &self.using)
    }

    pub(crate) fn lookup_compile_time_value(&self, name: &str) -> Option<Value> {
        self.lookup_compile_time_const(name).or_else(|| {
            // A dotted reference resolves as a qualified enum member when
            // its prefix names exactly one registered enum type
            // (IEC_DEVIATIONS DEV-042); the bare-member fallback below
            // covers the unqualified form.
            let numeric = if name.contains('.') {
                self.registry
                    .resolve_qualified_enum_member(name)
                    .map(|(_, _, value)| value)
            } else {
                match self.registry.resolve_enum_value_by_name(name) {
                    trust_hir::symbols::EnumValueResolution::Resolved(value) => Some(value),
                    trust_hir::symbols::EnumValueResolution::NotFound
                    | trust_hir::symbols::EnumValueResolution::Ambiguous => None,
                }
            };
            numeric.map(Value::LInt)
        })
    }

    pub(crate) fn register_compile_time_const(&mut self, name: &str, value: Value) {
        self.compile_time_consts.insert_local(name, value);
    }

    pub(crate) fn register_global_compile_time_const(&mut self, name: &str, value: Value) {
        self.compile_time_consts.insert_global(name, value);
    }

    pub(crate) fn eval_compile_time_const_expr(&self, expr: &Expr) -> Result<Value, CompileError> {
        crate::helper_eval::eval_const_expr_with_resolver_and_registry(
            expr,
            &self.profile,
            self.registry,
            self.dialect(),
            &|name| self.lookup_compile_time_value(name),
        )
        .map_err(|err| CompileError::new(err.to_string()))
    }

    /// The language that the check of the file uses; the IEC one for a text of no file, as a watch
    /// expression is.
    pub(in crate::harness) fn dialect(&self) -> Dialect {
        self.semantic_db
            .zip(self.semantic_file_id)
            .map_or(Dialect::Iec, |(db, file)| db.file_symbols(file).dialect())
    }

    /// The value at compile time of a named constant of the type `type_id` whose initial value is
    /// `expr`, which a constant expression elsewhere may then name (specification 03 §3, the
    /// constant qualifier). `None` for a constant whose type holds members, a structure's or a
    /// union's, also as an array's elements (IEC 61131-3 §6.4.4.6, Table 11): its value is many
    /// values (IEC §6.6.1.2.4), so it is the program's read-only storage, which takes its declared
    /// initial value as any variable does, and has no value at compile time.
    pub(crate) fn named_constant_value(
        &self,
        expr: &Expr,
        type_id: TypeId,
    ) -> Result<Option<Value>, CompileError> {
        if holds_members(self.registry, type_id) {
            return Ok(None);
        }
        let mut value = self.eval_compile_time_const_expr(expr)?;
        if self.dialect().is_codesys() && !matches!(value, Value::Array(_)) {
            value = stored_by_bits(value, type_id, self.registry, &self.profile);
        }
        coerce_evaluated_initializer_value(value, type_id, self.registry, &self.profile).map(Some)
    }
}

/// The most aliases and array levels followed from one type, past which a chain names no type.
const MAX_TYPE_DEPTH: usize = 64;

/// Whether a value of the type `type_id` holds members, through any alias and any array: a
/// structure or a union.
fn holds_members(registry: &TypeRegistry, type_id: TypeId) -> bool {
    let mut id = type_id;
    for _ in 0..MAX_TYPE_DEPTH {
        match registry.get(id) {
            Some(Type::Alias { target, .. }) => id = *target,
            Some(Type::Array { element, .. }) => id = *element,
            Some(Type::Struct { .. } | Type::Union { .. }) => return true,
            _ => return false,
        }
    }
    false
}
