//! The variables of the program as the compiled program lists them (specification 44 §5.7): each
//! global and each program instance's own variables, named as the runtime names them
//! (specification 10). The language server hands them to the servers' own rules to list what an
//! `expose` pattern of `runtime.toml` matches (specification 25 §12.6).

use smol_str::SmolStr;
use trust_hir::types::TypeRegistry;
use trust_hir::{Symbol, SymbolId, SymbolKind, Type, TypeId};

use super::{holds_value, ProgramPaths};

/// A variable that the compiled program lists among its variables: a global, or a variable that a
/// program instance holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramVariable {
    /// Its name as the runtime gives it: a global's own, after the names of the namespaces that
    /// hold its declaration (`Utility.Pressure`), or `Instance.Variable`.
    pub name: SmolStr,
    /// The program instance whose own variable it is; none for a global.
    pub program: Option<SmolStr>,
    /// Its own declared name.
    pub member: SmolStr,
    /// Its declared type, of [`ProgramPaths::declaration_types`].
    pub type_id: TypeId,
    /// Whether it is a constant.
    pub constant: bool,
    /// Whether it is an instance of a function block or a class, which holds no value of its own.
    pub instance: bool,
    /// Whether it is hidden (specification 10 §4.8): `{attribute 'hide'}` on its declaration, or a
    /// `VAR` local of a POU marked `{attribute 'hide_all_locals'}`.
    pub hidden: bool,
}

impl ProgramPaths<'_> {
    /// The variables of the program as the compiled program lists them: each global, a program's
    /// `VAR_GLOBAL` among them, then each program instance's own variables, which a temporary, a
    /// `VAR_EXTERNAL` or a `VAR_IN_OUT` is not. A directly represented variable that a body names
    /// (`%IX0.1`), which the runtime keeps as a global of its address's name, is not among them.
    pub fn variables(&self) -> Vec<ProgramVariable> {
        let globals = self
            .symbols
            .iter()
            .filter(|symbol| self.is_global(symbol.id))
            .map(|symbol| self.variable(symbol, self.global_name(symbol), None));
        let programs = self
            .running_programs()
            .into_iter()
            .flat_map(|(instance, program)| {
                self.symbols
                    .iter()
                    .filter(move |symbol| symbol.parent == Some(program))
                    .filter(|symbol| holds_value(&symbol.kind) && !self.is_global(symbol.id))
                    .map(move |symbol| {
                        let name = SmolStr::new(format!("{instance}.{}", symbol.name));
                        self.variable(symbol, name, Some(instance.clone()))
                    })
            });
        globals.chain(programs).collect()
    }

    /// The variables that `variable`'s instance of a function block or a class holds, as the
    /// compiled program lists its members (specification 44 §5.7): those of its base first, the
    /// furthest base first, then its own inputs, outputs and variables, each named after
    /// `variable` (`Main.Timer.Q`) and of no program instance. None for a variable that is no
    /// instance. A temporary, a `VAR_EXTERNAL` or a `VAR_IN_OUT`, whose argument the instance
    /// refers to, is not among them, nor a method's variable.
    pub fn members(&self, variable: &ProgramVariable) -> Vec<ProgramVariable> {
        if !variable.instance {
            return Vec::new();
        }
        let resolved = self.symbols.resolve_alias_type(variable.type_id);
        let Some(Type::FunctionBlock { name } | Type::Class { name }) =
            self.symbols.type_by_id(resolved)
        else {
            return Vec::new();
        };
        let Some(owner) = self.named_symbol(name) else {
            return Vec::new();
        };
        let mut owners = vec![owner];
        while let Some(base) = owners
            .last()
            .and_then(|last| self.symbols.base_symbols(*last).first().copied())
            .filter(|base| !owners.contains(base))
        {
            owners.push(base);
        }
        owners
            .into_iter()
            .rev()
            .flat_map(|owner| {
                self.symbols
                    .iter()
                    .filter(move |symbol| symbol.parent == Some(owner))
                    .filter(|symbol| holds_value(&symbol.kind))
            })
            .map(|symbol| {
                let name = SmolStr::new(format!("{}.{}", variable.name, symbol.name));
                self.variable(symbol, name, None)
            })
            .collect()
    }

    /// The program's declared types, whose ids [`ProgramVariable::type_id`] names.
    pub fn declaration_types(&self) -> TypeRegistry {
        self.symbols.declaration_types()
    }

    /// The variable that `symbol` declares, named `name`, of the program instance `program`.
    fn variable(
        &self,
        symbol: &Symbol,
        name: SmolStr,
        program: Option<SmolStr>,
    ) -> ProgramVariable {
        let resolved = self.symbols.resolve_alias_type(symbol.type_id);
        ProgramVariable {
            name,
            program,
            member: symbol.name.clone(),
            type_id: symbol.type_id,
            constant: symbol.kind == SymbolKind::Constant || symbol.is_constant,
            instance: matches!(
                self.symbols.type_by_id(resolved),
                Some(Type::FunctionBlock { .. } | Type::Class { .. })
            ),
            hidden: symbol.modifiers.hidden,
        }
    }

    /// The name that the runtime gives the global `symbol`: its own, after the names of the
    /// namespaces that hold its declaration, outermost first, as a program's `VAR_GLOBAL` in a
    /// namespace is named too.
    fn global_name(&self, symbol: &Symbol) -> SmolStr {
        let mut parts = vec![symbol.name.clone()];
        let mut parent = symbol.parent;
        while let Some(owner) = parent.and_then(|id| self.symbols.get(id)) {
            if matches!(owner.kind, SymbolKind::Namespace) {
                parts.push(owner.name.clone());
            }
            parent = owner.parent;
        }
        parts.reverse();
        SmolStr::new(parts.join("."))
    }

    /// The names of the program instances that run the program `program`, letter case ignored:
    /// those that the configuration names, or in a project without a configuration the program's
    /// own name; none for a name that is no program.
    pub fn instances_of(&self, program: &str) -> Vec<SmolStr> {
        self.running_programs()
            .into_iter()
            .filter(|(_, id)| {
                self.symbols
                    .get(*id)
                    .is_some_and(|symbol| symbol.name.eq_ignore_ascii_case(program))
            })
            .map(|(instance, _)| instance)
            .collect()
    }

    /// Each program instance that runs, by its name, with the program that it runs: those that the
    /// configuration names, or in a project without a configuration each program under its own
    /// name.
    fn running_programs(&self) -> Vec<(SmolStr, SymbolId)> {
        let configured = self.configured.iter().filter_map(|(instance, program)| {
            Some((self.symbols.get(*instance)?.name.clone(), *program))
        });
        let own = self
            .symbols
            .iter()
            .filter(|symbol| self.runs_under_own_name(symbol.id))
            .map(|symbol| (symbol.name.clone(), symbol.id));
        configured.chain(own).collect()
    }
}
