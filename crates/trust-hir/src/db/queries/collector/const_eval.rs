use super::const_utils::*;
use super::diagnostics::is_pou_kind;
use super::*;
use crate::symbols::{constant_part_refusal_by, EnumValueResolution};
use crate::types::POINTER_REFERENCE_HANDLE_SIZE_BYTES;

impl SymbolCollector<'_> {
    pub(super) fn evaluate_constants(&mut self) {
        let keys: Vec<_> = self.const_exprs.keys().cloned().collect();
        let mut guard = FxHashSet::default();
        for (scope, name) in keys {
            let key = const_key(&scope, name.as_str());
            if let Err(err) =
                self.try_resolve_const_value_for_scope(name.as_str(), &scope, &mut guard)
                && let Some(expr) = self.const_exprs.get(&key).cloned()
                && self.declares_constant(&key, expr.text_range())
            {
                let err = match err {
                    // The integer evaluation stops at the first operand that it cannot work out,
                    // such as the real literal of `1.5 + Limits.High`, before it reaches a part of
                    // a constant with members, which the check of initializers leaves to this
                    // report.
                    ConstEvalError::NotConstant => self
                        .constant_part_in(&expr)
                        .map_or(ConstEvalError::NotConstant, ConstEvalError::ConstantPart),
                    err => err,
                };
                self.report_const_eval_error(err, expr.text_range());
            }
        }
    }

    /// The refusal of the first part of a constant with members that `expr` reads as a value, in
    /// the order of its text (specification 03 §3). `SIZEOF` reads only its operand's type.
    fn constant_part_in(&self, expr: &SyntaxNode) -> Option<String> {
        let scopes = scope_chain_for_node(expr);
        let mut walk = expr.preorder();
        while let Some(event) = walk.next() {
            let rowan::WalkEvent::Enter(node) = event else {
                continue;
            };
            match node.kind() {
                SyntaxKind::SizeOfExpr => walk.skip_subtree(),
                SyntaxKind::FieldExpr => {
                    if let Some(refusal) = self.constant_part(&node, &scopes) {
                        return Some(refusal);
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Whether this file declares the constant `key` with its initializer at `range`, so that its
    /// failure is reported here.
    fn declares_constant(&self, key: &(Option<SmolStr>, SmolStr), range: TextRange) -> bool {
        self.own_constants
            .as_ref()
            .is_none_or(|own| own.get(key) == Some(&range))
    }

    pub(super) fn eval_int_expr_in_scope(
        &mut self,
        node: &SyntaxNode,
        scopes: &[Option<SmolStr>],
    ) -> Option<i64> {
        match self.try_eval_optional_int_expr_in_scope(node, scopes) {
            Ok(value) => value,
            Err(err) => {
                self.report_const_eval_error(err, node.text_range());
                None
            }
        }
    }

    pub(super) fn try_eval_optional_int_expr_in_scope(
        &mut self,
        node: &SyntaxNode,
        scopes: &[Option<SmolStr>],
    ) -> Result<Option<i64>, ConstEvalError> {
        let mut guard = FxHashSet::default();
        match self.try_eval_int_expr(node, scopes, &mut guard, false) {
            Ok(value) => Ok(Some(value)),
            Err(ConstEvalError::NotConstant) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Declaration-size evaluation (string lengths, array dimension bounds):
    /// the CODESYS vendor leniency lets the expression name a plain
    /// initializer-backed variable, not only true constants
    /// (docs/IEC_DEVIATIONS.md DEV-033). Other const contexts must not use this.
    pub(super) fn try_eval_declared_size_expr_in_scope(
        &mut self,
        node: &SyntaxNode,
        scopes: &[Option<SmolStr>],
    ) -> Result<Option<i64>, ConstEvalError> {
        let mut guard = FxHashSet::default();
        match self.try_eval_int_expr(node, scopes, &mut guard, true) {
            Ok(value) => Ok(Some(value)),
            Err(ConstEvalError::NotConstant) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Reporting variant of `try_eval_declared_size_expr_in_scope`.
    pub(super) fn eval_declared_size_expr_in_scope(
        &mut self,
        node: &SyntaxNode,
        scopes: &[Option<SmolStr>],
    ) -> Option<i64> {
        match self.try_eval_declared_size_expr_in_scope(node, scopes) {
            Ok(value) => value,
            Err(err) => {
                self.report_const_eval_error(err, node.text_range());
                None
            }
        }
    }

    pub(super) fn try_eval_int_expr(
        &mut self,
        node: &SyntaxNode,
        scopes: &[Option<SmolStr>],
        guard: &mut FxHashSet<(Option<SmolStr>, SmolStr)>,
        declared: bool,
    ) -> Result<i64, ConstEvalError> {
        match node.kind() {
            SyntaxKind::Literal => {
                parse_int_literal_from_node(node).ok_or(ConstEvalError::NotConstant)
            }
            SyntaxKind::SizeOfExpr => self.try_eval_sizeof_int_expr(node, scopes, guard),
            SyntaxKind::NameRef | SyntaxKind::FieldExpr => {
                let parts = qualified_const_parts(node).ok_or(ConstEvalError::NotConstant)?;
                let name = parts.last().cloned().ok_or(ConstEvalError::NotConstant)?;
                if parts.len() > 1 {
                    let scope = Some(qualified_name_string(&parts[..parts.len() - 1]));
                    let resolved =
                        self.try_resolve_const_value_for_scope(name.as_str(), &scope, guard);
                    if declared
                        && matches!(
                            resolved,
                            Err(ConstEvalError::UndefinedName(_))
                                | Err(ConstEvalError::NotConstant)
                        )
                        && let Ok(value) =
                            self.try_resolve_declared_value_for_scope(name.as_str(), &scope, guard)
                    {
                        return Ok(value);
                    }
                    if matches!(resolved, Err(ConstEvalError::UndefinedName(_)))
                        && let Some(symbol_id) = self.table.resolve_qualified(&parts)
                        && self
                            .table
                            .get(symbol_id)
                            .is_some_and(|symbol| !symbol.is_constant)
                    {
                        return Err(ConstEvalError::NotConstant);
                    }
                    if declared
                        && self.table.dialect().is_codesys()
                        && matches!(resolved, Err(ConstEvalError::UndefinedName(_)))
                        && !self.reference_root_is_non_namespace_value(parts[0].as_str())
                        && let Some(value) =
                            self.resolve_unique_leaf_size_value(name.as_str(), guard)
                    {
                        return Ok(value);
                    }
                    if matches!(resolved, Err(ConstEvalError::UndefinedName(_)))
                        && let Some(refusal) = self.constant_part(node, scopes)
                    {
                        return Err(ConstEvalError::ConstantPart(refusal));
                    }
                    return resolved;
                }
                match self.try_resolve_const_value(&name, scopes, guard) {
                    Ok(value) => Ok(value),
                    Err(ConstEvalError::UndefinedName(_)) => {
                        if declared
                            && let Some(value) =
                                self.lookup_declared_value_in_scopes(name.as_str(), scopes, guard)
                        {
                            return Ok(value);
                        }
                        let mut imported = None;
                        for scope in using_scopes_for_node(node) {
                            match self.try_resolve_const_value_for_scope(
                                name.as_str(),
                                &scope,
                                guard,
                            ) {
                                Ok(value) if imported.replace(value).is_some() => {
                                    return Err(ConstEvalError::AmbiguousName(name));
                                }
                                Ok(_) | Err(ConstEvalError::UndefinedName(_)) => {}
                                Err(error) => return Err(error),
                            }
                        }
                        if let Some(value) = imported {
                            return Ok(value);
                        }
                        match self.table.resolve_enum_value_by_name(name.as_str()) {
                            EnumValueResolution::Resolved(value) => Ok(value),
                            EnumValueResolution::NotFound => {
                                Err(ConstEvalError::UndefinedName(name))
                            }
                            EnumValueResolution::Ambiguous => {
                                Err(ConstEvalError::AmbiguousName(name))
                            }
                        }
                    }
                    Err(err) => Err(err),
                }
            }
            SyntaxKind::ParenExpr => node
                .children()
                .next()
                .ok_or(ConstEvalError::NotConstant)
                .and_then(|child| self.try_eval_int_expr(&child, scopes, guard, declared)),
            SyntaxKind::UnaryExpr => {
                let op = unary_op_from_node(node).ok_or(ConstEvalError::NotConstant)?;
                let expr = node.children().next().ok_or(ConstEvalError::NotConstant)?;
                let value = self.try_eval_int_expr(&expr, scopes, guard, declared)?;
                match op {
                    IntUnaryOp::Plus => Ok(value),
                    IntUnaryOp::Minus => value.checked_neg().ok_or(ConstEvalError::IntegerOverflow),
                }
            }
            SyntaxKind::BinaryExpr => {
                let children: Vec<_> = node.children().collect();
                if children.len() < 2 {
                    return Err(ConstEvalError::NotConstant);
                }
                let lhs = self.try_eval_int_expr(&children[0], scopes, guard, declared)?;
                let rhs =
                    self.try_eval_int_expr(&children[children.len() - 1], scopes, guard, declared)?;
                match binary_op_from_node(node).ok_or(ConstEvalError::NotConstant)? {
                    IntBinaryOp::Add => lhs.checked_add(rhs).ok_or(ConstEvalError::IntegerOverflow),
                    IntBinaryOp::Sub => lhs.checked_sub(rhs).ok_or(ConstEvalError::IntegerOverflow),
                    IntBinaryOp::Mul => lhs.checked_mul(rhs).ok_or(ConstEvalError::IntegerOverflow),
                    IntBinaryOp::Div => {
                        if rhs == 0 {
                            Err(ConstEvalError::DivideByZero)
                        } else {
                            lhs.checked_div(rhs).ok_or(ConstEvalError::IntegerOverflow)
                        }
                    }
                    IntBinaryOp::Mod => {
                        if rhs == 0 {
                            Err(ConstEvalError::DivideByZero)
                        } else {
                            lhs.checked_rem(rhs).ok_or(ConstEvalError::IntegerOverflow)
                        }
                    }
                    IntBinaryOp::Power => {
                        if rhs < 0 {
                            Err(ConstEvalError::NegativeExponent)
                        } else {
                            lhs.checked_pow(rhs as u32)
                                .ok_or(ConstEvalError::IntegerOverflow)
                        }
                    }
                }
            }
            _ => Err(ConstEvalError::NotConstant),
        }
    }

    fn try_eval_sizeof_int_expr(
        &mut self,
        node: &SyntaxNode,
        scopes: &[Option<SmolStr>],
        guard: &mut FxHashSet<(Option<SmolStr>, SmolStr)>,
    ) -> Result<i64, ConstEvalError> {
        let type_id = if let Some(type_ref) = node
            .children()
            .find(|child| child.kind() == SyntaxKind::TypeRef)
        {
            self.resolve_type_from_ref(&type_ref)
        } else {
            let expr = node
                .children()
                .find(|child| {
                    matches!(
                        child.kind(),
                        SyntaxKind::Literal
                            | SyntaxKind::NameRef
                            | SyntaxKind::BinaryExpr
                            | SyntaxKind::UnaryExpr
                            | SyntaxKind::CallExpr
                            | SyntaxKind::IndexExpr
                            | SyntaxKind::FieldExpr
                            | SyntaxKind::DerefExpr
                            | SyntaxKind::AddrExpr
                            | SyntaxKind::ParenExpr
                            | SyntaxKind::ThisExpr
                            | SyntaxKind::SuperExpr
                            | SyntaxKind::SizeOfExpr
                    )
                })
                .ok_or(ConstEvalError::NotConstant)?;
            self.sizeof_operand_type_in_scope(&expr, scopes, guard)
                .ok_or(ConstEvalError::NotConstant)?
        };

        let size = self
            .sizeof_type_bytes(type_id)
            .ok_or(ConstEvalError::NotConstant)?;
        i64::try_from(size).map_err(|_| ConstEvalError::IntegerOverflow)
    }

    fn sizeof_operand_type_in_scope(
        &mut self,
        node: &SyntaxNode,
        scopes: &[Option<SmolStr>],
        guard: &mut FxHashSet<(Option<SmolStr>, SmolStr)>,
    ) -> Option<TypeId> {
        match node.kind() {
            SyntaxKind::ParenExpr => node
                .children()
                .next()
                .and_then(|child| self.sizeof_operand_type_in_scope(&child, scopes, guard)),
            SyntaxKind::NameRef => {
                let name = first_ident_token(node)?.text().to_string();
                if let Some(symbol_id) = self.table.resolve(&name, self.table.current_scope()) {
                    let symbol = self.table.get(symbol_id)?;
                    if !symbol.is_type() {
                        return Some(symbol.type_id);
                    }
                }
                let name = SmolStr::new(name);
                let type_id =
                    self.resolve_type_path_at(std::slice::from_ref(&name), Some(node.text_range()));
                (type_id != TypeId::UNKNOWN).then_some(type_id)
            }
            _ => {
                let _ = (scopes, guard);
                None
            }
        }
    }

    pub(super) fn sizeof_type_bytes(&self, type_id: TypeId) -> Option<u64> {
        let mut stack = Vec::new();
        self.sizeof_type_bytes_inner(type_id, &mut stack)
    }

    fn sizeof_type_bytes_inner(&self, type_id: TypeId, stack: &mut Vec<TypeId>) -> Option<u64> {
        if stack.contains(&type_id) {
            return None;
        }
        stack.push(type_id);

        let ty = self.table.type_by_id(type_id)?;
        let result = match ty {
            Type::Alias { target, .. } => self.sizeof_type_bytes_inner(*target, stack),
            Type::Subrange { base, .. } => self.sizeof_type_bytes_inner(*base, stack),
            Type::Enum { base, .. } => self.sizeof_type_bytes_inner(*base, stack),
            Type::Array {
                element,
                dimensions,
            } => {
                if dimensions
                    .iter()
                    .any(|(lower, upper)| *lower == 0 && *upper == i64::MAX)
                {
                    None
                } else {
                    let element_size = self.sizeof_type_bytes_inner(*element, stack)?;
                    let len = dimensions.iter().try_fold(1u64, |total, (lower, upper)| {
                        let len = upper.checked_sub(*lower)?.checked_add(1)?;
                        let len = u64::try_from(len).ok()?;
                        total.checked_mul(len)
                    })?;
                    element_size.checked_mul(len)
                }
            }
            Type::Struct { fields, .. } => {
                if fields.iter().any(|field| field.address.is_some()) {
                    let mut end = 0u128;
                    for field in fields {
                        let address = field.address.as_deref()?;
                        let resolved = self.table.resolve_alias_type(field.type_id);
                        let width = if matches!(self.table.type_by_id(resolved), Some(Type::Bool)) {
                            1
                        } else {
                            u128::from(self.sizeof_type_bytes_inner(field.type_id, stack)?)
                                .checked_mul(8)?
                        };
                        let (_, field_end) =
                            super::types::relative_address_bit_interval(address, width)?;
                        end = end.max(field_end);
                    }
                    u64::try_from(end.div_ceil(8)).ok()
                } else {
                    // A packed structure is laid out by its pack mode (specification 02 §3.5.2),
                    // and any other at natural alignment, its padding included (specification 29
                    // §1).
                    let mode = self
                        .table
                        .struct_pack(type_id)
                        .unwrap_or(crate::types::NATURAL_PACK_MODE);
                    let mut members = Vec::with_capacity(fields.len());
                    for field in fields {
                        members.push((
                            self.sizeof_type_bytes_inner(field.type_id, stack)?,
                            self.sizeof_alignment(field.type_id)?,
                        ));
                    }
                    crate::types::packed_layout(&members, mode).map(|layout| layout.size)
                }
            }
            Type::Union { variants, .. } => {
                let mut max = 0u64;
                for variant in variants {
                    max = max.max(self.sizeof_type_bytes_inner(variant.type_id, stack)?);
                }
                Some(max)
            }
            Type::String {
                max_len: Some(max_len),
            } => Some(u64::from(*max_len)),
            Type::WString {
                max_len: Some(max_len),
            } => u64::from(*max_len).checked_mul(2),
            Type::Pointer { .. } | Type::Reference { .. } => {
                Some(POINTER_REFERENCE_HANDLE_SIZE_BYTES)
            }
            Type::FunctionBlock { .. }
            | Type::Class { .. }
            | Type::Interface { .. }
            | Type::String { max_len: None }
            | Type::WString { max_len: None } => None,
            _ => ty.bit_size().map(|bits| u64::from(bits.div_ceil(8))),
        };

        let _ = stack.pop();
        result
    }

    /// The alignment a member of type `type_id` keeps in a structure (specification 02 §3.5.2,
    /// specification 29 §1): an elementary value's size, 1 for a `STRING`, 2 for a `WSTRING`, the
    /// address width for a reference or a pointer, an array's element's, a structure's largest
    /// member alignment, at most its own pack mode's, and 1 for a `STRUCT OVERLAP`.
    fn sizeof_alignment(&self, type_id: TypeId) -> Option<u64> {
        let mut stack = Vec::new();
        self.sizeof_alignment_inner(type_id, &mut stack)
    }

    fn sizeof_alignment_inner(&self, type_id: TypeId, stack: &mut Vec<TypeId>) -> Option<u64> {
        if stack.contains(&type_id) {
            return None;
        }
        stack.push(type_id);

        let result = match self.table.type_by_id(type_id)? {
            Type::Alias { target, .. } => self.sizeof_alignment_inner(*target, stack),
            Type::Subrange { base, .. } | Type::Enum { base, .. } => {
                self.sizeof_alignment_inner(*base, stack)
            }
            Type::Array { element, .. } => self.sizeof_alignment_inner(*element, stack),
            // An overlap is held as the bytes of its backing, where its members' relative
            // addresses place them, so it lies at the next byte wherever it is held
            // (specification 29 §1; specification 34 MEM-12).
            Type::Struct { .. } if self.table.is_overlapping_struct_type(type_id) => Some(1),
            Type::Struct { fields, .. } => {
                let mut align = 1;
                for field in fields {
                    align = align.max(self.sizeof_alignment_inner(field.type_id, stack)?);
                }
                Some(match self.table.struct_pack(type_id) {
                    Some(mode) => align.min(crate::types::pack_alignment(mode)),
                    None => align,
                })
            }
            Type::Union { variants, .. } => {
                let mut align = 1;
                for variant in variants {
                    align = align.max(self.sizeof_alignment_inner(variant.type_id, stack)?);
                }
                Some(align)
            }
            Type::String { .. } => Some(1),
            Type::WString { .. } => Some(2),
            _ => self.sizeof_type_bytes(type_id),
        };

        let _ = stack.pop();
        result
    }

    pub(super) fn try_resolve_const_value(
        &mut self,
        name: &str,
        scopes: &[Option<SmolStr>],
        guard: &mut FxHashSet<(Option<SmolStr>, SmolStr)>,
    ) -> Result<i64, ConstEvalError> {
        let mut last_err = ConstEvalError::UndefinedName(SmolStr::new(name));
        for scope in scopes {
            match self.try_resolve_const_value_for_scope(name, scope, guard) {
                Ok(value) => return Ok(value),
                Err(ConstEvalError::UndefinedName(_)) => {
                    last_err = ConstEvalError::UndefinedName(SmolStr::new(name));
                }
                Err(err) => return Err(err),
            }
        }
        Err(last_err)
    }

    pub(super) fn try_resolve_const_value_for_scope(
        &mut self,
        name: &str,
        scope: &Option<SmolStr>,
        guard: &mut FxHashSet<(Option<SmolStr>, SmolStr)>,
    ) -> Result<i64, ConstEvalError> {
        let key = const_key(scope, name);
        if let Some(value) = self.const_values.get(&key) {
            return Ok(*value);
        }
        if let Some(value) = self.table.const_value(scope, name) {
            self.const_values.insert(key, value);
            return Ok(value);
        }
        let expr = self
            .const_exprs
            .get(&key)
            .cloned()
            .ok_or_else(|| ConstEvalError::UndefinedName(SmolStr::new(name)))?;
        if !guard.insert(key.clone()) {
            return Err(ConstEvalError::CyclicDependency(key.1));
        }
        let scopes = scope_chain_for_node(&expr);
        let value = self.try_eval_int_expr(&expr, &scopes, guard, false);
        guard.remove(&key);
        let value = value?;
        self.const_values.insert(key, value);
        Ok(value)
    }

    /// Resolves a plain variable's declared initial value for
    /// declaration-size evaluation. The initializer itself is evaluated
    /// strictly: it may depend on literals and true constants, never on
    /// other mutable declarations.
    fn try_resolve_declared_value_for_scope(
        &mut self,
        name: &str,
        scope: &Option<SmolStr>,
        guard: &mut FxHashSet<(Option<SmolStr>, SmolStr)>,
    ) -> Result<i64, ConstEvalError> {
        let key = const_key(scope, name);
        if let Some(value) = self.declared_values.get(&key) {
            return Ok(*value);
        }
        let expr = self
            .declared_exprs
            .get(&key)
            .cloned()
            .ok_or_else(|| ConstEvalError::UndefinedName(SmolStr::new(name)))?;
        if !guard.insert(key.clone()) {
            return Err(ConstEvalError::CyclicDependency(key.1));
        }
        let scopes = scope_chain_for_node(&expr);
        let value = self.try_eval_int_expr(&expr, &scopes, guard, false);
        guard.remove(&key);
        let value = value?;
        self.declared_values.insert(key, value);
        Ok(value)
    }

    fn lookup_declared_value_in_scopes(
        &mut self,
        name: &str,
        scopes: &[Option<SmolStr>],
        guard: &mut FxHashSet<(Option<SmolStr>, SmolStr)>,
    ) -> Option<i64> {
        for scope in scopes {
            if let Ok(value) = self.try_resolve_declared_value_for_scope(name, scope, guard) {
                return Some(value);
            }
        }
        None
    }

    /// Whether the reference's first segment names a non-namespace value in
    /// scope (a variable, FB instance, POU…). Such a reference is a member
    /// access, not a qualified constant, so the unique-leaf size tolerance
    /// must not rebind it (IEC_DEVIATIONS 2026-10-25).
    fn reference_root_is_non_namespace_value(&self, root: &str) -> bool {
        self.table
            .resolve(root, self.table.current_scope())
            .is_some_and(|symbol_id| {
                self.table
                    .get(symbol_id)
                    .is_some_and(|symbol| !matches!(symbol.kind, SymbolKind::Namespace))
            })
    }

    /// Declaration-size tolerance for flattened library containers
    /// (IEC_DEVIATIONS 2026-10-25): when strict resolution misses — the
    /// dotted reference names a GVL level a library stub flattened away
    /// (`WagoTypesLog.LogParameter.MAX_LOG_MSG_LEN` over namespace-level
    /// constants) — the reference's last segment may still match exactly
    /// one constant or declared value table-wide. Multiple matches stay
    /// unresolved so the strict diagnostic surfaces; callers gate this on
    /// `declared` (declaration-size contexts only), on the CODESYS language
    /// profile (under the IEC rules a dotted reference names an existing
    /// container path) and on the reference root not being a scope-local
    /// value, and bare names never take this path (an unimported
    /// namespace's operand must stay unimported).
    fn resolve_unique_leaf_size_value(
        &mut self,
        leaf: &str,
        guard: &mut FxHashSet<(Option<SmolStr>, SmolStr)>,
    ) -> Option<i64> {
        let mut matched: Option<(Option<SmolStr>, SmolStr)> = None;
        for key in self.const_exprs.keys() {
            if key.1.eq_ignore_ascii_case(leaf) {
                if matched.is_some() {
                    return None;
                }
                matched = Some(key.clone());
            }
        }
        for key in self.declared_exprs.keys() {
            if key.1.eq_ignore_ascii_case(leaf) {
                if matched.is_some() {
                    return None;
                }
                matched = Some(key.clone());
            }
        }
        let (scope, name) = matched?;
        match self.try_resolve_const_value_for_scope(name.as_str(), &scope, guard) {
            Ok(value) => Some(value),
            Err(_) => self
                .try_resolve_declared_value_for_scope(name.as_str(), &scope, guard)
                .ok(),
        }
    }

    pub(super) fn report_const_eval_error(
        &mut self,
        err: ConstEvalError,
        range: text_size::TextRange,
    ) {
        match err {
            ConstEvalError::CyclicDependency(name) => self.diagnostics.error(
                DiagnosticCode::CyclicDependency,
                range,
                format!("cyclic constant reference involving '{name}'"),
            ),
            ConstEvalError::DivideByZero => self.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                range,
                "constant expression divides by zero",
            ),
            ConstEvalError::IntegerOverflow => self.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                range,
                "constant expression overflows",
            ),
            ConstEvalError::NegativeExponent => self.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                range,
                "integer exponent must be non-negative",
            ),
            ConstEvalError::UndefinedName(name) => self.diagnostics.error(
                DiagnosticCode::UndefinedVariable,
                range,
                format!("undefined constant '{name}'"),
            ),
            ConstEvalError::AmbiguousName(name) => self.diagnostics.error(
                DiagnosticCode::CannotResolve,
                range,
                format!("ambiguous enum value '{name}'"),
            ),
            ConstEvalError::ConstantPart(refusal) => {
                self.diagnostics
                    .error(DiagnosticCode::InvalidOperation, range, refusal);
            }
            ConstEvalError::NotConstant => {}
        }
    }

    /// Why `node`, a path read from `scopes` where a value is needed at compile time, is refused
    /// when it reads a member of a constant whose type holds members (specification 03 §3): a
    /// constant that its first name names as the project's merge resolves it, or else one that a
    /// qualified path names, in this file's table or another file's, below `scopes` or a namespace
    /// that the read uses.
    fn constant_part(&self, node: &SyntaxNode, scopes: &[Option<SmolStr>]) -> Option<String> {
        let scope = self.scope_of(node);
        // A `USING` makes its namespace's names visible before the global names.
        let global = scopes
            .iter()
            .position(Option::is_none)
            .unwrap_or(scopes.len());
        let mut visible = scopes[..global].to_vec();
        visible.extend(using_scopes_for_node(node));
        visible.extend_from_slice(&scopes[global..]);
        constant_part_refusal_by(node, |names| {
            match self.first_name_in_project(&names[0], scope) {
                Some(members) => members.then_some(1),
                None => match self.table.path_root(names, scope) {
                    Some((taken, symbol)) => {
                        self.table.is_constant_with_members(symbol).then_some(taken)
                    }
                    None => self.project_constant_with_members(names, &visible),
                },
            }
        })
    }

    /// Whether `name`, the first name of a path read from `scope`, names a constant whose type
    /// holds members, as the project's merge resolves it (`SymbolTable::resolve`). At each scope
    /// from `scope` outward, it names a symbol of the scope, in this file or, for a namespace or
    /// the global scope, in another file of the project, else a member of a namespace that the
    /// scope uses, wherever the project declares it. Before the merge, this file's table knows
    /// neither another file's members of a namespace nor the namespaces that it declares, so
    /// another file's `Library.Limits`, which `USING Library;` makes visible, comes before this
    /// file's global `Limits`. `Some(false)` for any other symbol but a namespace, and for a name
    /// that two used namespaces declare, which names nothing; `None` for a namespace or nothing.
    fn first_name_in_project(&self, name: &SmolStr, scope: ScopeId) -> Option<bool> {
        let decide = |table: &SymbolTable, id: SymbolId| {
            let symbol = table.get(id)?;
            (!matches!(symbol.kind, SymbolKind::Namespace))
                .then(|| table.is_constant_with_members(symbol))
        };
        let mut current = Some(scope);
        while let Some(id) = current {
            let scope = self.table.get_scope(id)?;
            if let Some(symbol) = scope.lookup_local(name) {
                return decide(&self.table, symbol);
            }
            if let Some(path) = self.namespace_path(id) {
                let namespace = (!path.is_empty()).then(|| qualified_name_string(&path));
                if let Some(members) = self.project_constant_at(&namespace, name) {
                    return Some(members);
                }
            }
            let mut used: Vec<(SmolStr, Option<bool>)> = Vec::new();
            for using in &scope.using_directives {
                let namespace = qualified_name_string(&using.path);
                let mut parts = using.path.clone();
                parts.push(name.clone());
                let found = match self.table.resolve_qualified(&parts) {
                    Some(symbol) => Some(decide(&self.table, symbol)),
                    None => self
                        .project_constant_at(&Some(namespace.clone()), name)
                        .map(Some),
                };
                if let Some(found) = found
                    && !used
                        .iter()
                        .any(|(seen, _)| seen.eq_ignore_ascii_case(&namespace))
                {
                    used.push((namespace, found));
                }
            }
            match used.as_slice() {
                [] => current = scope.parent,
                [(_, found)] => return *found,
                _ => return Some(false),
            }
        }
        None
    }

    /// The names of the namespace whose scope `scope` is, the outermost first: none for the
    /// global scope, and `None` for a scope that no other file adds to, such as a program
    /// organization unit's.
    fn namespace_path(&self, scope: ScopeId) -> Option<Vec<SmolStr>> {
        let scope = self.table.get_scope(scope)?;
        match scope.kind {
            ScopeKind::Global => Some(Vec::new()),
            ScopeKind::Namespace => {
                let mut path = Vec::new();
                let mut owner = scope.owner;
                while let Some(symbol) = owner.and_then(|id| self.table.get(id)) {
                    if !matches!(symbol.kind, SymbolKind::Namespace) {
                        return None;
                    }
                    path.push(symbol.name.clone());
                    owner = symbol.parent;
                }
                path.reverse();
                (!path.is_empty()).then_some(path)
            }
            _ => None,
        }
    }

    /// How many of `names`, the names along a path read from `scopes`, name a constant of another
    /// file of the project whose type holds members, as `project_constant_at` tells it: the first
    /// name below one of `scopes`, the innermost first, or a qualified path.
    fn project_constant_with_members(
        &self,
        names: &[SmolStr],
        scopes: &[Option<SmolStr>],
    ) -> Option<usize> {
        (1..names.len()).find_map(|taken| {
            // Where the first `taken` names put the constant: the first name below each of
            // `scopes`, the innermost first, or the last of them below the names before it.
            let places: Vec<(Option<SmolStr>, &SmolStr)> = if taken == 1 {
                scopes
                    .iter()
                    .map(|scope| (scope.clone(), &names[0]))
                    .collect()
            } else {
                vec![(
                    Some(qualified_name_string(&names[..taken - 1])),
                    &names[taken - 1],
                )]
            };
            places.into_iter().find_map(|(scope, name)| {
                self.project_constant_at(&scope, name)
                    .map(|members| members.then_some(taken))
            })
        })?
    }

    /// Whether the constant `name` of the namespace `scope`, or of the global scope (`None`), as
    /// the project declares it in another file, holds members: by its initial value, which lists
    /// members, `(Count := 4)`, or the members of its elements, `[(Count := 2), (Count := 3)]`, or
    /// else by its declaration in that file's table, whose type tells for a constant without an
    /// initial value and for one that copies another constant (`Fallback : Range := Default;`).
    /// `None` where the project declares no such constant.
    fn project_constant_at(&self, scope: &Option<SmolStr>, name: &SmolStr) -> Option<bool> {
        let initial_value = self.const_exprs.get(&const_key(scope, name.as_str()));
        if initial_value.is_some_and(|initial_value| {
            initial_value.kind() == SyntaxKind::InitializerList
                || (initial_value.kind() == SyntaxKind::ArrayInitializer
                    && initial_value
                        .descendants()
                        .any(|node| node.kind() == SyntaxKind::InitializerList))
        }) {
            return Some(true);
        }
        let mut path: Vec<SmolStr> = scope
            .iter()
            .flat_map(|scope| scope.split('.').map(SmolStr::new))
            .collect();
        path.push(name.clone());
        self.other_tables
            .iter()
            .find_map(|table| {
                let symbol = table.get(table.resolve_qualified(&path)?)?;
                (!matches!(symbol.kind, SymbolKind::Namespace))
                    .then(|| table.is_constant_with_members(symbol))
            })
            // A constant that no other table knows, whose initial value lists no members, holds
            // none that this file can tell.
            .or_else(|| initial_value.map(|_| false))
    }

    /// The scope from which `node` names its operands: that of its program organization unit,
    /// else that of its namespace, else the scope being collected.
    fn scope_of(&self, node: &SyntaxNode) -> ScopeId {
        node.ancestors()
            .find(|ancestor| is_pou_kind(ancestor.kind()))
            .and_then(|pou| {
                pou.children()
                    .find(|child| child.kind() == SyntaxKind::Name)
            })
            .and_then(|name| name_from_node(&name))
            .and_then(|(name, range)| self.table.lookup_by_name_range(name.as_str(), range))
            .and_then(|pou| self.table.scope_for_owner(pou))
            .or_else(|| self.namespace_scope_of(node))
            .unwrap_or_else(|| self.table.current_scope())
    }

    /// The scope of the namespace that holds `node`, the innermost one. The constants are worked
    /// out after the collection has left every namespace, so the scope being collected no longer
    /// tells: a namespace's `VAR_GLOBAL CONSTANT Span : LREAL := 1.5 + Limits.High;` reads the
    /// `Limits` of its namespace.
    fn namespace_scope_of(&self, node: &SyntaxNode) -> Option<ScopeId> {
        let mut namespaces: Vec<_> = node
            .ancestors()
            .filter(|ancestor| ancestor.kind() == SyntaxKind::Namespace)
            .collect();
        namespaces.reverse();
        let mut path = Vec::new();
        for namespace in namespaces {
            let (parts, _) = qualified_name_parts(&namespace)?;
            path.extend(parts.into_iter().map(|(name, _)| name));
        }
        let namespace = self.table.resolve_qualified(&path)?;
        self.table.scope_for_owner(namespace)
    }
}
