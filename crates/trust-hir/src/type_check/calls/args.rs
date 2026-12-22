use super::super::standard::is_execution_param;
use super::*;

impl<'a, 'b> CallChecker<'a, 'b> {
    fn writable_target_path(&self, node: &SyntaxNode) -> Option<Vec<SmolStr>> {
        match node.kind() {
            SyntaxKind::ParenExpr => node
                .children()
                .next()
                .and_then(|inner| self.writable_target_path(&inner)),
            SyntaxKind::NameRef => self
                .checker
                .resolve_ref()
                .get_name_from_ref(node)
                .map(|name| vec![SmolStr::new(name.to_ascii_uppercase())]),
            SyntaxKind::FieldExpr => {
                let mut children = node.children();
                let base = children.next()?;
                let member = children.next()?;
                let mut path = self.writable_target_path(&base)?;
                let name = self.checker.resolve_ref().get_name_from_ref(&member)?;
                path.push(SmolStr::new(format!(".{}", name.to_ascii_uppercase())));
                Some(path)
            }
            SyntaxKind::IndexExpr => {
                let mut children = node.children();
                let base = children.next()?;
                let mut path = self.writable_target_path(&base)?;
                for index in children {
                    let normalized = index
                        .text()
                        .to_string()
                        .chars()
                        .filter(|character| !character.is_whitespace())
                        .collect::<String>()
                        .to_ascii_uppercase();
                    path.push(SmolStr::new(format!("[{normalized}]")));
                }
                Some(path)
            }
            SyntaxKind::DerefExpr => {
                let mut path = node
                    .children()
                    .next()
                    .and_then(|base| self.writable_target_path(&base))?;
                path.push(SmolStr::new("^"));
                Some(path)
            }
            _ => None,
        }
    }

    pub(in crate::type_check) fn check_writable_argument_aliases(
        &mut self,
        params: &[ParamInfo],
        bound: &BoundArgs,
    ) {
        let mut targets: Vec<(Vec<SmolStr>, TextRange)> = Vec::new();
        for (param, argument) in params.iter().zip(bound.assigned.iter()) {
            if !matches!(param.direction, ParamDirection::Out | ParamDirection::InOut) {
                continue;
            }
            let Some(argument) = argument else {
                continue;
            };
            let Some(path) = self.writable_target_path(&argument.expr) else {
                continue;
            };
            if targets.iter().any(|(existing, _)| {
                path.starts_with(existing.as_slice()) || existing.starts_with(path.as_slice())
            }) {
                self.checker.diagnostics.error(
                    DiagnosticCode::InvalidArgumentType,
                    argument.range,
                    "writable call connections cannot target the same or overlapping storage",
                );
            } else {
                targets.push((path, argument.range));
            }
        }
    }

    /// Binds the call's arguments to `params`. `outputs_positional` keeps the full positional
    /// association (functions and methods, and an IEC project's function blocks); a function
    /// block invocation under the CODESYS profile passes `false` — positional association covers
    /// the input and in-out formals in declaration order, output formals bind only by name with
    /// `=>` (docs/IEC_DEVIATIONS.md DEV-044).
    pub(in crate::type_check) fn bind_call_arguments(
        &mut self,
        params: &[ParamInfo],
        node: &SyntaxNode,
        outputs_positional: bool,
    ) -> BoundArgs {
        self.bind_call_arguments_with_aliases(params, node, &[], outputs_positional)
    }

    pub(in crate::type_check) fn bind_call_arguments_with_aliases(
        &mut self,
        params: &[ParamInfo],
        node: &SyntaxNode,
        aliases: &[(&str, &str)],
        outputs_positional: bool,
    ) -> BoundArgs {
        let args = self.collect_call_args(node);
        let arg_count = args.len();

        if params.is_empty() {
            if arg_count > 0 {
                self.checker.diagnostics.error(
                    DiagnosticCode::WrongArgumentCount,
                    node.text_range(),
                    format!("expected 0 arguments, found {}", arg_count),
                );
            }
            return BoundArgs {
                assigned: Vec::new(),
                formal_call: false,
            };
        }

        let formal_call = args.is_empty()
            || args
                .iter()
                .any(|arg| arg.assign != CallArgAssign::Positional);

        let mut assigned: Vec<Option<CallArg>> = vec![None; params.len()];

        let param_index = |name: &str| -> Option<usize> {
            if let Some(index) = params
                .iter()
                .position(|param| param.name.eq_ignore_ascii_case(name))
            {
                return Some(index);
            }

            let alias = aliases.iter().find_map(|(alias, canonical)| {
                if alias.eq_ignore_ascii_case(name) {
                    Some(*canonical)
                } else {
                    None
                }
            })?;

            params
                .iter()
                .position(|param| param.name.eq_ignore_ascii_case(alias))
        };

        if formal_call {
            // In a function-block invocation under the CODESYS profile, positional association
            // covers the input and in-out formals in declaration order; output formals bind only
            // by name with '=>'. Functions and methods keep full positional association (e.g.
            // SPLIT_DATE), as does an IEC project's function block.
            let positional_params: Vec<_> = params
                .iter()
                .enumerate()
                .filter(|(_, param)| {
                    !is_execution_param(param)
                        && (outputs_positional || param.direction != ParamDirection::Out)
                })
                .collect();
            let mut positional_iter = positional_params.iter();
            let mut positional_count = 0usize;
            let mut positional_overflow = false;
            let mut saw_formal = false;

            for arg in args {
                if arg.assign == CallArgAssign::Positional {
                    if saw_formal {
                        self.checker.diagnostics.error(
                            DiagnosticCode::InvalidArgumentType,
                            arg.range,
                            "positional arguments must precede formal arguments",
                        );
                        continue;
                    }
                    positional_count += 1;
                    if let Some((param_index, _)) = positional_iter.next() {
                        assigned[*param_index] = Some(arg);
                    } else {
                        positional_overflow = true;
                    }
                    continue;
                }

                saw_formal = true;
                if arg.assign == CallArgAssign::RefAssign {
                    self.checker.diagnostics.error(
                        DiagnosticCode::InvalidArgumentType,
                        arg.range,
                        "parameter assignment cannot use '?='",
                    );
                    continue;
                }

                let Some(name) = &arg.name else {
                    self.checker.diagnostics.error(
                        DiagnosticCode::InvalidArgumentType,
                        arg.range,
                        "formal call arguments must be named",
                    );
                    continue;
                };

                if let Some(index) = param_index(name.as_str()) {
                    if assigned[index].is_some() {
                        self.checker.diagnostics.error(
                            DiagnosticCode::InvalidArgumentType,
                            arg.range,
                            format!("argument '{}' specified more than once", name),
                        );
                    } else {
                        assigned[index] = Some(arg);
                    }
                } else {
                    self.checker.diagnostics.error(
                        DiagnosticCode::CannotResolve,
                        arg.range,
                        unknown_parameter(name),
                    );
                }
            }

            if positional_overflow {
                self.checker.diagnostics.error(
                    DiagnosticCode::WrongArgumentCount,
                    node.text_range(),
                    format!(
                        "expected {} positional arguments, found {}",
                        positional_params.len(),
                        positional_count
                    ),
                );
            }
        } else {
            let positional_params: Vec<_> = params
                .iter()
                .enumerate()
                .filter(|(_, param)| {
                    !is_execution_param(param)
                        && (outputs_positional || param.direction != ParamDirection::Out)
                })
                .collect();

            if arg_count != positional_params.len() {
                self.checker.diagnostics.error(
                    DiagnosticCode::WrongArgumentCount,
                    node.text_range(),
                    format!(
                        "expected {} arguments, found {}",
                        positional_params.len(),
                        arg_count
                    ),
                );
            }

            for (arg, (param_index, _)) in args.into_iter().zip(positional_params.iter()) {
                assigned[*param_index] = Some(arg);
            }
        }

        if formal_call {
            for (param, arg) in params.iter().zip(assigned.iter()) {
                if arg.is_none() && matches!(param.direction, ParamDirection::InOut) {
                    self.checker.diagnostics.error(
                        DiagnosticCode::InvalidArgumentType,
                        node.text_range(),
                        format!("missing binding for in-out parameter '{}'", param.name),
                    );
                }
            }
        }

        for (param, arg) in params.iter().zip(assigned.iter()) {
            if let Some(arg) = arg
                && matches!(param.direction, ParamDirection::Out | ParamDirection::InOut)
            {
                self.checker.record_written_argument(&arg.expr);
            }
        }

        BoundArgs {
            assigned,
            formal_call,
        }
    }

    pub(in crate::type_check) fn check_bound_call_argument_types(
        &mut self,
        params: &[ParamInfo],
        bound: &BoundArgs,
    ) {
        let formal_call = bound.formal_call;
        for (param, arg) in params.iter().zip(bound.assigned.iter()) {
            let Some(arg) = arg else {
                continue;
            };

            if formal_call {
                match param.direction {
                    ParamDirection::Out => {
                        if arg.assign != CallArgAssign::Arrow {
                            self.checker.diagnostics.error(
                                DiagnosticCode::InvalidArgumentType,
                                arg.range,
                                format!("output parameter '{}' must use '=>'", param.name),
                            );
                            continue;
                        }
                    }
                    _ => {
                        if arg.assign == CallArgAssign::Arrow {
                            self.checker.diagnostics.error(
                                DiagnosticCode::InvalidArgumentType,
                                arg.range,
                                format!("parameter '{}' is not VAR_OUTPUT; use ':='", param.name),
                            );
                            continue;
                        }
                    }
                }
            }

            let arg_type = self.checker.expr().check_expression(&arg.expr);

            match param.direction {
                ParamDirection::In => {
                    // An open call takes the parameter's bit string type (specification 05 §5.2.1).
                    let arg_type = if self
                        .checker
                        .contextualize_open_bit(param.type_id, &arg.expr)
                    {
                        param.type_id
                    } else {
                        arg_type
                    };
                    // `0` for a `POINTER TO` parameter is `NULL` (specification 02 §4.2).
                    let arg_type = self
                        .checker
                        .take_zero_as_null(param.type_id, &arg.expr)
                        .unwrap_or(arg_type);
                    let errors_before = self.checker.diagnostics.error_count();
                    let context_literal = self
                        .checker
                        .is_contextual_int_literal(param.type_id, &arg.expr)
                        || self
                            .checker
                            .is_contextual_real_literal(param.type_id, &arg.expr)
                        || self
                            .checker
                            .is_contextual_char_literal(param.type_id, &arg.expr);
                    if self.checker.is_assignable(param.type_id, arg_type) || context_literal {
                        if self.checker.refuse_abstract_input_argument(
                            &param.name,
                            param.type_id,
                            arg_type,
                            arg.range,
                        ) {
                            continue;
                        }
                        self.checker.check_reference_input_argument(
                            &param.name,
                            param.type_id,
                            &arg.expr,
                            arg_type,
                            arg.range,
                        );
                        self.checker.check_string_literal_assignment(
                            param.type_id,
                            &arg.expr,
                            arg_type,
                        );
                        if !context_literal {
                            self.checker.warn_implicit_conversion(
                                param.type_id,
                                arg_type,
                                arg.range,
                            );
                        }
                    } else {
                        let message = self.invalid_argument_type_message(param, arg_type);
                        if self
                            .checker
                            .is_integer_bit_string_binding(param.type_id, arg_type)
                        {
                            // CODESYS narrows integer/bit-string call
                            // arguments with a warning (IEC_DEVIATIONS 2026-10-28).
                            self.checker.diagnostics.warning(
                                DiagnosticCode::InvalidArgumentType,
                                arg.range,
                                message,
                            );
                        } else if self.checker.is_pointer_target_lenient_binding(
                            param.type_id,
                            arg_type,
                            &arg.expr,
                        ) {
                            // CODESYS binds these pointers: silently from an explicit
                            // ADR(...), with a warning from any other (DEV-039).
                            if !is_explicit_adr(&arg.expr) {
                                self.checker.diagnostics.warning(
                                    DiagnosticCode::InvalidArgumentType,
                                    arg.range,
                                    message,
                                );
                            }
                        } else if self.checker.gives_the_pointer_behind(
                            param.type_id,
                            arg_type,
                            &arg.expr,
                        ) {
                            self.checker.diagnostics.warning(
                                DiagnosticCode::InvalidArgumentType,
                                arg.range,
                                self.checker
                                    .pointer_behind_message(param.type_id, &arg.expr),
                            );
                        } else {
                            self.checker.diagnostics.error(
                                DiagnosticCode::InvalidArgumentType,
                                arg.range,
                                message,
                            );
                        }
                    }
                    if self.checker.diagnostics.error_count() == errors_before {
                        self.checker
                            .check_untyped_literal_range(param.type_id, &arg.expr, true);
                    }
                }
                ParamDirection::Out => {
                    if !self.checker.is_valid_lvalue(&arg.expr) {
                        self.checker.diagnostics.error(
                            DiagnosticCode::InvalidArgumentType,
                            arg.range,
                            format!("output parameter '{}' must be assignable", param.name),
                        );
                        continue;
                    }
                    if self.checker.is_constant_target(&arg.expr) {
                        self.checker.diagnostics.error(
                            DiagnosticCode::InvalidArgumentType,
                            arg.range,
                            format!(
                                "output parameter '{}' cannot bind to a constant",
                                param.name
                            ),
                        );
                        continue;
                    }
                    if let Some(resolved) = self.checker.assignment_target_symbol(&arg.expr) {
                        self.checker
                            .stmt()
                            .check_loop_restriction(resolved.id, arg.range);
                    }
                    if self.checker.is_assignable(arg_type, param.type_id) {
                        self.checker
                            .warn_implicit_conversion(arg_type, param.type_id, arg.range);
                    } else {
                        self.checker.diagnostics.error(
                            DiagnosticCode::InvalidArgumentType,
                            arg.range,
                            self.invalid_output_argument_type_message(param, arg_type),
                        );
                    }
                }
                ParamDirection::InOut => {
                    if !self.checker.is_valid_lvalue(&arg.expr) {
                        self.checker.diagnostics.error(
                            DiagnosticCode::InvalidArgumentType,
                            arg.range,
                            format!("in-out parameter '{}' must be assignable", param.name),
                        );
                        continue;
                    }
                    if self.checker.is_constant_target(&arg.expr) {
                        self.checker.diagnostics.error(
                            DiagnosticCode::InvalidArgumentType,
                            arg.range,
                            format!(
                                "in-out parameter '{}' cannot bind to a constant",
                                param.name
                            ),
                        );
                        continue;
                    }
                    if let Some(resolved) = self.checker.assignment_target_symbol(&arg.expr) {
                        self.checker
                            .stmt()
                            .check_loop_restriction(resolved.id, arg.range);
                    }

                    if self.in_out_argument_types_compatible(param.type_id, arg_type) {
                        self.checker
                            .warn_implicit_conversion(param.type_id, arg_type, arg.range);
                        self.checker
                            .warn_implicit_conversion(arg_type, param.type_id, arg.range);
                    } else {
                        self.checker.diagnostics.error(
                            DiagnosticCode::InvalidArgumentType,
                            arg.range,
                            self.invalid_in_out_argument_type_message(param, arg_type),
                        );
                    }
                }
            }
        }
    }

    pub(in crate::type_check) fn check_typed_args_against_params(
        &mut self,
        params: &[ParamInfo],
        typed: &[Option<(CallArg, TypeId)>],
    ) {
        for (param, arg) in params.iter().zip(typed.iter()) {
            let Some((arg, arg_type)) = arg.as_ref() else {
                continue;
            };
            let arg_type = *arg_type;

            match param.direction {
                ParamDirection::In => {
                    let arg_type = if self
                        .checker
                        .contextualize_open_bit(param.type_id, &arg.expr)
                    {
                        param.type_id
                    } else {
                        arg_type
                    };
                    // `0` for a `POINTER TO` parameter is `NULL` (specification 02 §4.2).
                    let arg_type = self
                        .checker
                        .take_zero_as_null(param.type_id, &arg.expr)
                        .unwrap_or(arg_type);
                    let errors_before = self.checker.diagnostics.error_count();
                    let context_literal = self
                        .checker
                        .is_contextual_int_literal(param.type_id, &arg.expr)
                        || self
                            .checker
                            .is_contextual_real_literal(param.type_id, &arg.expr)
                        || self
                            .checker
                            .is_contextual_char_literal(param.type_id, &arg.expr);
                    if self.checker.is_assignable(param.type_id, arg_type) || context_literal {
                        self.checker.check_string_literal_assignment(
                            param.type_id,
                            &arg.expr,
                            arg_type,
                        );
                        if !context_literal {
                            self.checker.warn_implicit_conversion(
                                param.type_id,
                                arg_type,
                                arg.range,
                            );
                        }
                    } else {
                        let message = self.invalid_argument_type_message(param, arg_type);
                        if self
                            .checker
                            .is_integer_bit_string_binding(param.type_id, arg_type)
                        {
                            // CODESYS narrows integer/bit-string call
                            // arguments with a warning (IEC_DEVIATIONS 2026-10-28).
                            self.checker.diagnostics.warning(
                                DiagnosticCode::InvalidArgumentType,
                                arg.range,
                                message,
                            );
                        } else if self.checker.is_pointer_target_lenient_binding(
                            param.type_id,
                            arg_type,
                            &arg.expr,
                        ) {
                            // CODESYS binds these pointers: silently from an explicit
                            // ADR(...), with a warning from any other (DEV-039).
                            if !is_explicit_adr(&arg.expr) {
                                self.checker.diagnostics.warning(
                                    DiagnosticCode::InvalidArgumentType,
                                    arg.range,
                                    message,
                                );
                            }
                        } else if self.checker.gives_the_pointer_behind(
                            param.type_id,
                            arg_type,
                            &arg.expr,
                        ) {
                            self.checker.diagnostics.warning(
                                DiagnosticCode::InvalidArgumentType,
                                arg.range,
                                self.checker
                                    .pointer_behind_message(param.type_id, &arg.expr),
                            );
                        } else {
                            self.checker.diagnostics.error(
                                DiagnosticCode::InvalidArgumentType,
                                arg.range,
                                message,
                            );
                        }
                    }
                    if self.checker.diagnostics.error_count() == errors_before {
                        self.checker
                            .check_untyped_literal_range(param.type_id, &arg.expr, true);
                    }
                }
                ParamDirection::Out => {
                    if self.checker.is_assignable(arg_type, param.type_id) {
                        self.checker
                            .warn_implicit_conversion(arg_type, param.type_id, arg.range);
                    } else {
                        self.checker.diagnostics.error(
                            DiagnosticCode::InvalidArgumentType,
                            arg.range,
                            self.invalid_output_argument_type_message(param, arg_type),
                        );
                    }
                }
                ParamDirection::InOut => {
                    if self.in_out_argument_types_compatible(param.type_id, arg_type) {
                        self.checker
                            .warn_implicit_conversion(param.type_id, arg_type, arg.range);
                        self.checker
                            .warn_implicit_conversion(arg_type, param.type_id, arg.range);
                    } else {
                        self.checker.diagnostics.error(
                            DiagnosticCode::InvalidArgumentType,
                            arg.range,
                            self.invalid_in_out_argument_type_message(param, arg_type),
                        );
                    }
                }
            }
        }
    }

    fn invalid_argument_type_message(&self, param: &ParamInfo, arg_type: TypeId) -> String {
        self.pointer_target_mismatch_message(param, arg_type)
            .unwrap_or_else(|| {
                format!(
                    "expected '{}' for parameter '{}'",
                    self.checker.type_name(param.type_id),
                    param.name
                )
            })
    }

    fn in_out_argument_types_compatible(&self, formal: TypeId, actual: TypeId) -> bool {
        let formal_resolved = self.checker.resolve_alias_type(formal);
        let actual_resolved = self.checker.resolve_alias_type(actual);
        match (
            self.checker.symbols.type_by_id(formal_resolved),
            self.checker.symbols.type_by_id(actual_resolved),
        ) {
            (
                Some(Type::String {
                    max_len: formal_len,
                }),
                Some(Type::String {
                    max_len: actual_len,
                }),
            )
            | (
                Some(Type::WString {
                    max_len: formal_len,
                }),
                Some(Type::WString {
                    max_len: actual_len,
                }),
            ) => {
                // CODESYS binds in-out strings across declared capacities:
                // the vendor buffer idiom (a STRING(1) formal whose real
                // capacity arrives in a separate size argument, e.g.
                // WagoAppString.StrAppend) only works that way, and
                // copy-back safety is the callee's contract through that
                // size argument (IEC_DEVIATIONS 2026-10-28). Other profiles
                // keep the capacity-equality rule.
                formal_len == actual_len || self.checker.symbols.dialect().is_codesys()
            }
            _ => {
                (self.checker.is_assignable(formal, actual)
                    && self.checker.is_assignable(actual, formal))
                    || self.derived_instance_for_in_out(formal, actual)
            }
        }
    }

    /// Whether `actual` is a function block or class type derived from `formal` that declares no
    /// in-out of its own, nor does any type between them: an in-out of `formal` takes an instance
    /// of it (IEC 61131-3 §6.6.8.3). Additional inputs and outputs are allowed, which the standard
    /// leaves to the implementer (`docs/IEC_DECISIONS.md`).
    fn derived_instance_for_in_out(&self, formal: TypeId, actual: TypeId) -> bool {
        let (Some(base), Some(derived)) = (
            self.checker.type_owner_symbol(formal),
            self.checker.type_owner_symbol(actual),
        ) else {
            return false;
        };
        let class_like = |id: SymbolId| {
            self.checker.symbols.get(id).is_some_and(|symbol| {
                matches!(symbol.kind, SymbolKind::FunctionBlock | SymbolKind::Class)
            })
        };
        if base == derived
            || !class_like(base)
            || !class_like(derived)
            || !self.checker.resolve_ref().is_same_or_derived(derived, base)
        {
            return false;
        }
        let mut current = derived;
        for _ in 0..self.checker.symbols.len() {
            if current == base {
                return true;
            }
            let adds_in_out = self.checker.symbols.iter().any(|symbol| {
                symbol.parent == Some(current)
                    && matches!(
                        symbol.kind,
                        SymbolKind::Parameter {
                            direction: ParamDirection::InOut
                        }
                    )
            });
            if adds_in_out {
                return false;
            }
            let Some(next) = self.checker.symbols.extends_name(current).and_then(|name| {
                self.checker
                    .symbols
                    .resolve_oop_reference_for_owner(current, name.as_str())
            }) else {
                return false;
            };
            current = next;
        }
        false
    }

    fn invalid_output_argument_type_message(&self, param: &ParamInfo, arg_type: TypeId) -> String {
        self.pointer_target_mismatch_message(param, arg_type)
            .unwrap_or_else(|| {
                format!(
                    "output parameter '{}' expects '{}'",
                    param.name,
                    self.checker.type_name(param.type_id)
                )
            })
    }

    fn invalid_in_out_argument_type_message(&self, param: &ParamInfo, arg_type: TypeId) -> String {
        self.pointer_target_mismatch_message(param, arg_type)
            .unwrap_or_else(|| {
                format!(
                    "in-out parameter '{}' expects '{}'",
                    param.name,
                    self.checker.type_name(param.type_id)
                )
            })
    }

    fn pointer_target_mismatch_message(
        &self,
        param: &ParamInfo,
        arg_type: TypeId,
    ) -> Option<String> {
        let expected = self.checker.resolve_alias_type(param.type_id);
        let actual = self.checker.resolve_alias_type(arg_type);
        let (
            Some(Type::Pointer {
                target: expected_target,
            }),
            Some(Type::Pointer {
                target: actual_target,
            }),
        ) = (
            self.checker.symbols.type_by_id(expected),
            self.checker.symbols.type_by_id(actual),
        )
        else {
            return None;
        };

        Some(format!(
            "pointer target mismatch for parameter '{}': expected pointer to '{}', got pointer to '{}'",
            param.name,
            self.checker.type_name(*expected_target),
            self.checker.type_name(*actual_target)
        ))
    }

    pub(in crate::type_check) fn collect_builtin_args(
        &mut self,
        params: &[ParamInfo],
        node: &SyntaxNode,
        outputs_positional: bool,
    ) -> (BoundArgs, Vec<Option<(CallArg, TypeId)>>) {
        let bound = self.bind_call_arguments(params, node, outputs_positional);
        let mut typed_args = Vec::with_capacity(params.len());

        for (param, arg) in params.iter().zip(bound.assigned.iter()) {
            let Some(arg) = arg else {
                typed_args.push(None);
                continue;
            };

            if bound.formal_call {
                match param.direction {
                    ParamDirection::Out => {
                        if arg.assign != CallArgAssign::Arrow {
                            self.checker.diagnostics.error(
                                DiagnosticCode::InvalidArgumentType,
                                arg.range,
                                format!("output parameter '{}' must use '=>'", param.name),
                            );
                            typed_args.push(None);
                            continue;
                        }
                    }
                    _ => {
                        if arg.assign == CallArgAssign::Arrow {
                            self.checker.diagnostics.error(
                                DiagnosticCode::InvalidArgumentType,
                                arg.range,
                                format!("parameter '{}' is not VAR_OUTPUT; use ':='", param.name),
                            );
                            typed_args.push(None);
                            continue;
                        }
                    }
                }
            }

            if matches!(param.direction, ParamDirection::Out | ParamDirection::InOut) {
                if !self.checker.is_valid_lvalue(&arg.expr) {
                    self.checker.diagnostics.error(
                        DiagnosticCode::InvalidArgumentType,
                        arg.range,
                        format!("parameter '{}' must be assignable", param.name),
                    );
                    typed_args.push(None);
                    continue;
                }
                if self.checker.is_constant_target(&arg.expr) {
                    self.checker.diagnostics.error(
                        DiagnosticCode::InvalidArgumentType,
                        arg.range,
                        format!("parameter '{}' cannot bind to a constant", param.name),
                    );
                    typed_args.push(None);
                    continue;
                }
            }

            let arg_type = self.checker.expr().check_expression(&arg.expr);
            typed_args.push(Some((arg.clone(), arg_type)));
        }

        (bound, typed_args)
    }

    pub(in crate::type_check) fn callable_parameters(
        &self,
        symbol_id: SymbolId,
        kind: &SymbolKind,
    ) -> Vec<ParamInfo> {
        let mut ids: Vec<SymbolId> = match kind {
            SymbolKind::Function { parameters, .. } | SymbolKind::Method { parameters, .. } => {
                parameters.clone()
            }
            _ => Vec::new(),
        };

        ids.sort_by_key(|id| id.0);
        if ids.is_empty() {
            // A function block's inputs, outputs and in-outs, after those it inherits from its
            // bases, base first and each in declaration order: a derived function block inherits
            // all variables of its base (IEC 61131-3 §6.6.7.2.7, §6.6.5), and a call of it
            // connects them too.
            for owner in self.inheritance_chain(symbol_id) {
                let mut own: Vec<SymbolId> = self
                    .checker
                    .symbols
                    .iter()
                    .filter(|sym| {
                        sym.parent == Some(owner)
                            && matches!(sym.kind, SymbolKind::Parameter { .. })
                    })
                    .map(|sym| sym.id)
                    .collect();
                own.sort_by_key(|id| id.0);
                ids.extend(own);
            }
        }

        ids.into_iter()
            .filter_map(|id| {
                self.checker.symbols.get(id).and_then(|sym| match sym.kind {
                    SymbolKind::Parameter { direction } => Some(ParamInfo {
                        name: sym.name.clone(),
                        type_id: sym.type_id,
                        direction,
                    }),
                    _ => None,
                })
            })
            .collect()
    }

    /// `symbol_id` and the types it extends, the furthest base first.
    fn inheritance_chain(&self, symbol_id: SymbolId) -> Vec<SymbolId> {
        let mut chain = vec![symbol_id];
        let mut current = symbol_id;
        while let Some(base) = self.checker.symbols.extends_name(current).and_then(|name| {
            self.checker
                .symbols
                .resolve_oop_reference_for_owner(current, name.as_str())
        }) {
            if chain.contains(&base) {
                break;
            }
            chain.push(base);
            current = base;
        }
        chain.reverse();
        chain
    }

    pub(in crate::type_check) fn collect_call_args(&self, node: &SyntaxNode) -> Vec<CallArg> {
        let mut args = Vec::new();
        let Some(arg_list) = node
            .children()
            .find(|child| child.kind() == SyntaxKind::ArgList)
        else {
            return args;
        };

        for arg in arg_list.children().filter(|n| n.kind() == SyntaxKind::Arg) {
            let name = arg
                .children()
                .find(|child| child.kind() == SyntaxKind::Name)
                .and_then(|child| self.checker.resolve_ref().get_name_from_ref(&child));
            let expr = arg
                .children()
                .find(|child| is_expression_kind(child.kind()));
            if let Some(expr) = expr {
                let assign = call_arg_assign(&arg);
                args.push(CallArg {
                    name,
                    expr,
                    range: arg.text_range(),
                    assign,
                });
            }
        }

        args
    }
}

fn call_arg_assign(node: &SyntaxNode) -> CallArgAssign {
    for token in node
        .children_with_tokens()
        .filter_map(|element| element.into_token())
    {
        match token.kind() {
            SyntaxKind::Assign => return CallArgAssign::Assign,
            SyntaxKind::Arrow => return CallArgAssign::Arrow,
            SyntaxKind::RefAssign => return CallArgAssign::RefAssign,
            _ => {}
        }
    }
    CallArgAssign::Positional
}

/// The refusal of a formal argument `name` the callee does not declare. `EN` and `ENO` are a POU's
/// own declarations (specification 04, "EN/ENO Mechanism"; IEC 61131-3 Ed.3 §6.6.1.5 lets the user
/// provide them), so their refusal names the declaration that gives a POU each.
fn unknown_parameter(name: &str) -> String {
    if name.eq_ignore_ascii_case("EN") {
        format!(
            "unknown parameter '{name}': only a POU that declares `EN : BOOL` among its inputs \
             takes an enable input"
        )
    } else if name.eq_ignore_ascii_case("ENO") {
        format!(
            "unknown parameter '{name}': only a POU that declares `ENO : BOOL` among its outputs \
             gives an enable output"
        )
    } else {
        format!("unknown parameter '{name}'")
    }
}
