use super::const_utils::*;
use super::*;
use crate::attributes::declares_attribute;
use crate::db::diagnostics::{is_expression_kind, resolve_pending_types_with_table};
use crate::semantic::{QualifiedName, SemanticOutcome, SemanticRole, LEGACY_UNKNOWN_TYPE_ID};
use crate::symbols::UsingResolution;
use crate::types::{checked_string_length, ArrayDimensionExt, StructField, UnionVariant};

impl SymbolCollector<'_> {
    pub(super) fn collect_type_symbols(&mut self, node: &SyntaxNode) {
        let mut pending: Option<(SmolStr, TextRange)> = None;
        let mut pending_extends: Option<SmolStr> = None;
        for child in node.children() {
            match child.kind() {
                SyntaxKind::Name => {
                    pending = name_from_node(&child);
                }
                SyntaxKind::ExtendsClause => {
                    pending_extends = qualified_name_parts(&child).map(|(parts, _)| {
                        let names: Vec<SmolStr> =
                            parts.iter().map(|(name, _)| name.clone()).collect();
                        qualified_name_string(&names)
                    });
                }
                SyntaxKind::StructDef
                | SyntaxKind::UnionDef
                | SyntaxKind::EnumDef
                | SyntaxKind::ArrayType
                | SyntaxKind::TypeRef => {
                    let Some((type_name, name_range)) = pending.take() else {
                        continue;
                    };
                    self.register_type_symbol(
                        &child,
                        type_name,
                        name_range,
                        pending_extends.take(),
                    );
                }
                _ => {}
            }
        }
    }

    pub(super) fn register_type_symbol(
        &mut self,
        type_def: &SyntaxNode,
        type_name: SmolStr,
        name_range: TextRange,
        extends_base: Option<SmolStr>,
    ) {
        let qualified_name = self.qualify_current_name(&type_name);
        self.register_type_symbol_with_qualified_name(
            type_def,
            type_name,
            qualified_name,
            name_range,
            extends_base,
        );
    }

    fn register_type_symbol_with_qualified_name(
        &mut self,
        type_def: &SyntaxNode,
        type_name: SmolStr,
        qualified_name: SmolStr,
        name_range: TextRange,
        extends_base: Option<SmolStr>,
    ) {
        let errors_before_formation = self.diagnostics.error_count();
        // Create TYPE symbol first with placeholder type_id, so that nested symbols
        // (like enum values) can have this symbol as their parent
        let predeclared_type_id = self
            .table
            .lookup_registered_type_name(qualified_name.as_str())
            .unwrap_or(TypeId::UNKNOWN);
        let mut symbol = Symbol::new(
            SymbolId::UNKNOWN,
            type_name,
            SymbolKind::Type,
            predeclared_type_id,
            name_range,
        );
        symbol.parent = self.current_parent();
        // IEC 61131-3 Ed.3 §6.9.2: `TYPE INTERNAL` makes every type of its block INTERNAL.
        if type_def
            .ancestors()
            .find(|node| node.kind() == SyntaxKind::TypeDecl)
            .is_some_and(|block| {
                explicit_visibility_from_node(&block) == Some(Visibility::Internal)
            })
        {
            symbol.visibility = Visibility::Internal;
        }
        self.refuse_internal_outside_namespace(&symbol, name_range);
        // An enumeration's CODESYS attributes stand before the `TYPE` keyword of its block
        // (specification 02 §3.1).
        if type_def.kind() == SyntaxKind::EnumDef
            && let Some(block) = type_def
                .ancestors()
                .find(|node| node.kind() == SyntaxKind::TypeDecl)
        {
            symbol.modifiers.qualified_only = declares_attribute(&block, "qualified_only");
            symbol.modifiers.strict = declares_attribute(&block, "strict");
        }
        let type_symbol_id = self.declare_symbol(symbol);

        // CODESYS DUT inheritance (vendor extension): record the base on the
        // TYPE symbol so field resolution and subtype checks can walk the
        // chain, including across files via the project symbol import.
        if let Some(base) = extends_base
            && type_def.kind() == SyntaxKind::StructDef
        {
            self.table.set_extends(type_symbol_id, vec![base]);
        }

        // Push TYPE symbol onto parent stack so enum values get it as parent
        self.parent_stack.push(type_symbol_id);

        let type_id = match type_def.kind() {
            SyntaxKind::StructDef => self.collect_struct_type(type_def, qualified_name.clone()),
            SyntaxKind::UnionDef => self.collect_union_type(type_def, qualified_name.clone()),
            SyntaxKind::EnumDef => self.collect_enum_type(type_def, qualified_name.clone()),
            SyntaxKind::ArrayType => {
                let target_type = self.collect_array_type(type_def);
                self.table.register_type(
                    qualified_name.clone(),
                    Type::Alias {
                        name: qualified_name.clone(),
                        target: target_type,
                    },
                )
            }
            SyntaxKind::TypeRef => {
                let target_type = self.resolve_type_from_ref(type_def);
                self.table.register_type(
                    qualified_name.clone(),
                    Type::Alias {
                        name: qualified_name.clone(),
                        target: target_type,
                    },
                )
            }
            _ => self.table.register_type(
                qualified_name.clone(),
                Type::Alias {
                    name: qualified_name.clone(),
                    target: TypeId::UNKNOWN,
                },
            ),
        };

        // Pop parent stack
        self.parent_stack.pop();

        // Update the TYPE symbol with the actual type_id
        if let Some(sym) = self.table.get_mut(type_symbol_id) {
            sym.type_id = type_id;
        }

        if let Some(type_decl) = type_def.parent() {
            let initializer = type_decl
                .children()
                .skip_while(|child| child.text_range() != type_def.text_range())
                .skip(1)
                .take_while(|child| child.kind() != SyntaxKind::Name)
                .find(|child| is_expression_kind(child.kind()));
            if let Some(initializer) = initializer {
                if self.table.is_overlapping_struct_type(type_id) {
                    self.diagnostics.error(
                        DiagnosticCode::InvalidOperation,
                        initializer.text_range(),
                        "STRUCT OVERLAP types cannot declare an explicit initializer",
                    );
                }
                self.check_aggregate_initializer_fields(type_id, &initializer);
                self.check_required_default_expression(type_id, &initializer);
                let initializer_id =
                    self.table
                        .register_initializer(crate::types::InitializerRecord {
                            range: initializer.text_range(),
                        });
                self.table
                    .set_type_default_initializer(type_id, initializer_id);
            }
        }

        if self.diagnostics.error_count() > errors_before_formation
            || self.type_formation_is_incomplete(type_id, &mut FxHashSet::default())
        {
            self.table.unpublish_type(type_id);
        }
    }

    fn type_formation_is_incomplete(
        &self,
        type_id: TypeId,
        visiting: &mut FxHashSet<TypeId>,
    ) -> bool {
        if type_id == TypeId::UNKNOWN {
            return true;
        }
        if !visiting.insert(type_id) {
            return false;
        }

        let incomplete = match self.table.type_by_id(type_id) {
            Some(Type::Alias { target, .. }) => {
                self.type_formation_is_incomplete(*target, visiting)
            }
            Some(Type::Array { element, .. }) => {
                self.type_formation_is_incomplete(*element, visiting)
            }
            Some(Type::Struct { fields, .. }) => fields
                .iter()
                .any(|field| self.type_formation_is_incomplete(field.type_id, visiting)),
            Some(Type::Union { variants, .. }) => variants
                .iter()
                .any(|variant| self.type_formation_is_incomplete(variant.type_id, visiting)),
            Some(Type::Pointer { target } | Type::Reference { target }) => {
                self.type_formation_is_incomplete(*target, visiting)
            }
            Some(Type::Subrange { base, .. } | Type::Enum { base, .. }) => {
                self.type_formation_is_incomplete(*base, visiting)
            }
            Some(_) => false,
            None => true,
        };
        visiting.remove(&type_id);
        incomplete
    }

    fn register_imported_carrier_type(
        &mut self,
        qualified_name: &SmolStr,
        kind: ProjectTypeKind,
    ) -> TypeId {
        let carrier_type = match kind {
            ProjectTypeKind::FunctionBlock => Type::FunctionBlock {
                name: qualified_name.clone(),
            },
            ProjectTypeKind::Class => Type::Class {
                name: qualified_name.clone(),
            },
            ProjectTypeKind::Interface => Type::Interface {
                name: qualified_name.clone(),
            },
            ProjectTypeKind::Data => {
                unreachable!("data project types are imported from TYPE declarations")
            }
        };
        self.table
            .register_type(qualified_name.clone(), carrier_type)
    }

    fn resolve_project_type_path_outcome(
        &mut self,
        parts: &[SmolStr],
        range: Option<TextRange>,
    ) -> SemanticOutcome<TypeId> {
        let Some(provider) = self.project_types else {
            return SemanticOutcome::Unknown {
                name: qualified_name_from_parts(parts),
                range,
            };
        };

        for candidate in self.project_type_candidates(parts) {
            let Some(entry) = provider.catalog_entry(candidate.as_str()) else {
                continue;
            };
            let imported = match entry.kind {
                ProjectTypeKind::Data => {
                    if self.importing_project_types.contains(candidate.as_str()) {
                        self.diagnose_project_type_import_cycle(&candidate, range);
                        return SemanticOutcome::SuppressedCascade {
                            primary: DiagnosticCode::CyclicDependency,
                            range,
                        };
                    } else {
                        self.importing_project_types.insert(candidate.clone());
                        let imported = provider
                            .load_type_declaration(candidate.as_str(), &entry)
                            .and_then(|decl| self.import_project_data_type(&candidate, &decl));
                        self.importing_project_types.remove(candidate.as_str());
                        imported.unwrap_or(LEGACY_UNKNOWN_TYPE_ID)
                    }
                }
                ProjectTypeKind::FunctionBlock
                | ProjectTypeKind::Class
                | ProjectTypeKind::Interface => {
                    self.register_imported_carrier_type(&candidate, entry.kind)
                }
            };
            if imported == TypeId::UNKNOWN {
                continue;
            }
            return SemanticOutcome::Resolved(imported);
        }

        SemanticOutcome::Unknown {
            name: qualified_name_from_parts(parts),
            range,
        }
    }

    fn diagnose_project_type_import_cycle(
        &mut self,
        candidate: &SmolStr,
        range: Option<TextRange>,
    ) {
        let should_emit = !self
            .diagnosed_project_type_import_failures
            .contains(candidate);
        for active in self.importing_project_types.iter() {
            self.diagnosed_project_type_import_failures
                .insert(active.clone());
        }
        self.diagnosed_project_type_import_failures
            .insert(candidate.clone());

        if should_emit {
            self.diagnostics.error(
                DiagnosticCode::CyclicDependency,
                range.unwrap_or_else(|| TextRange::empty(0.into())),
                format!("cyclic project type import involving '{}'", candidate),
            );
        }
    }

    fn import_project_data_type(
        &mut self,
        qualified_name: &SmolStr,
        decl: &SyntaxNode,
    ) -> Option<TypeId> {
        let type_def = if matches!(
            decl.kind(),
            SyntaxKind::StructDef
                | SyntaxKind::UnionDef
                | SyntaxKind::EnumDef
                | SyntaxKind::ArrayType
                | SyntaxKind::TypeRef
        ) {
            decl.clone()
        } else {
            decl.children().find(|child| {
                matches!(
                    child.kind(),
                    SyntaxKind::StructDef
                        | SyntaxKind::UnionDef
                        | SyntaxKind::EnumDef
                        | SyntaxKind::ArrayType
                        | SyntaxKind::TypeRef
                )
            })?
        };
        let (_, namespace_parts) = split_imported_type_name(qualified_name)?;
        let previous_namespace = self.namespace_override.replace(namespace_parts);
        let type_id = self.register_imported_data_type(&type_def, qualified_name.clone());
        self.namespace_override = previous_namespace;
        (type_id != TypeId::UNKNOWN).then_some(type_id)
    }

    fn register_imported_data_type(
        &mut self,
        type_def: &SyntaxNode,
        qualified_name: SmolStr,
    ) -> TypeId {
        match type_def.kind() {
            SyntaxKind::StructDef => self.collect_struct_type(type_def, qualified_name),
            SyntaxKind::UnionDef => self.collect_union_type(type_def, qualified_name),
            SyntaxKind::EnumDef => self.collect_imported_enum_type(type_def, qualified_name),
            SyntaxKind::ArrayType => {
                let target_type = self.collect_array_type(type_def);
                self.table.register_type(
                    qualified_name.clone(),
                    Type::Alias {
                        name: qualified_name,
                        target: target_type,
                    },
                )
            }
            SyntaxKind::TypeRef => {
                let target_type = self.resolve_type_from_ref(type_def);
                self.table.register_type(
                    qualified_name.clone(),
                    Type::Alias {
                        name: qualified_name,
                        target: target_type,
                    },
                )
            }
            _ => unreachable!(
                "unsupported TYPE declaration shape should not reach type registration"
            ),
        }
    }

    pub(super) fn collect_struct_type(&mut self, node: &SyntaxNode, name: SmolStr) -> TypeId {
        let mut fields = Vec::new();
        let mut seen_fields = FxHashMap::default();
        let is_overlap = node
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .any(|token| token.kind() == SyntaxKind::KwOverlap);

        for var_decl in node.children().filter(|n| n.kind() == SyntaxKind::VarDecl) {
            let (field_names, field_type, direct_address) = self.extract_var_decl_info(&var_decl);
            let initializer = var_decl.children().find(|n| is_expression_kind(n.kind()));
            let default_initializer = initializer.as_ref().map(|expr| {
                self.table
                    .register_initializer(crate::types::InitializerRecord {
                        range: expr.text_range(),
                    })
            });
            if let Some(expr) = initializer.as_ref() {
                if is_overlap {
                    self.diagnostics.error(
                        DiagnosticCode::InvalidOperation,
                        expr.text_range(),
                        "STRUCT OVERLAP members cannot declare initializers",
                    );
                }
                self.check_string_initializer(field_type, expr);
                self.check_aggregate_initializer_fields(field_type, expr);
                self.check_required_default_expression(field_type, expr);
            }
            for (field_name, range) in field_names {
                self.validate_identifier(
                    &field_name,
                    range,
                    self.table.dialect().is_codesys() && is_contextual_keyword_name(&field_name),
                );
                let key = field_name.to_ascii_uppercase();
                if let Some(previous) = seen_fields.insert(key, range) {
                    self.diagnostics.add(
                        Diagnostic::error(
                            DiagnosticCode::DuplicateDeclaration,
                            range,
                            format!("duplicate structure field '{}'", field_name),
                        )
                        .with_related(previous, "previously declared here"),
                    );
                }
                fields.push(StructField {
                    name: field_name,
                    type_id: field_type,
                    address: direct_address.clone(),
                    default_initializer,
                });
            }
        }

        self.validate_struct_relative_layout(&fields, is_overlap, node.text_range());
        let type_id = self.table.register_struct_type(name, fields);
        if is_overlap {
            self.table.register_overlapping_struct_type(type_id);
        }
        self.collect_struct_pack(node, type_id);
        type_id
    }

    /// The pack mode of `{attribute 'pack_mode' := 'n'}` before the `TYPE` keyword of the block
    /// that declares the structure `node` (specification 02 §3.5.2); any value but `0`, `1`, `2`,
    /// `4` and `8` is an error.
    fn collect_struct_pack(&mut self, node: &SyntaxNode, type_id: TypeId) {
        let Some(entry) = node
            .ancestors()
            .find(|ancestor| ancestor.kind() == SyntaxKind::TypeDecl)
            .and_then(|block| crate::attributes::attribute_entry(&block, "pack_mode"))
        else {
            return;
        };
        match crate::types::parse_pack_mode(&entry.value) {
            Some(mode) => self.table.register_struct_pack(type_id, mode),
            None => self.diagnostics.add(Diagnostic::error(
                DiagnosticCode::OutOfRange,
                entry.range,
                format!(
                    "'{}' is no pack mode: pack_mode takes 0, 1, 2, 4 or 8",
                    entry.value
                ),
            )),
        }
    }

    fn validate_struct_relative_layout(
        &mut self,
        fields: &[StructField],
        is_overlap: bool,
        range: TextRange,
    ) {
        if is_overlap {
            return;
        }

        let mut occupied = Vec::new();
        for field in fields {
            let Some(address) = field.address.as_deref() else {
                continue;
            };
            let Some(bit_width) = self.type_storage_bit_width(field.type_id) else {
                continue;
            };
            let Some((start, end)) = relative_address_bit_interval(address, bit_width) else {
                continue;
            };
            if occupied
                .iter()
                .any(|(other_start, other_end)| start < *other_end && *other_start < end)
            {
                self.diagnostics.error(
                    DiagnosticCode::InvalidOperation,
                    range,
                    "relative structure fields overlap; declare STRUCT OVERLAP to share backing bits",
                );
                return;
            }
            occupied.push((start, end));
        }
    }

    pub(super) fn collect_union_type(&mut self, node: &SyntaxNode, name: SmolStr) -> TypeId {
        let mut variants = Vec::new();
        let mut seen_variants = FxHashMap::default();

        for var_decl in node.children().filter(|n| n.kind() == SyntaxKind::VarDecl) {
            let (field_names, field_type, direct_address) = self.extract_var_decl_info(&var_decl);
            let initializer = var_decl.children().find(|n| is_expression_kind(n.kind()));
            let default_initializer = initializer.as_ref().map(|expr| {
                self.table
                    .register_initializer(crate::types::InitializerRecord {
                        range: expr.text_range(),
                    })
            });
            if let Some(expr) = initializer.as_ref() {
                self.check_string_initializer(field_type, expr);
                self.check_aggregate_initializer_fields(field_type, expr);
                self.check_required_default_expression(field_type, expr);
            }
            for (field_name, range) in field_names {
                self.validate_identifier(
                    &field_name,
                    range,
                    self.table.dialect().is_codesys() && is_contextual_keyword_name(&field_name),
                );
                let key = field_name.to_ascii_uppercase();
                if let Some(previous) = seen_variants.insert(key, range) {
                    self.diagnostics.add(
                        Diagnostic::error(
                            DiagnosticCode::DuplicateDeclaration,
                            range,
                            format!("duplicate union variant '{}'", field_name),
                        )
                        .with_related(previous, "previously declared here"),
                    );
                }
                variants.push(UnionVariant {
                    name: field_name,
                    type_id: field_type,
                    address: direct_address.clone(),
                    default_initializer,
                });
            }
        }

        self.table.register_union_type(name, variants)
    }

    pub(super) fn collect_enum_type(&mut self, node: &SyntaxNode, name: SmolStr) -> TypeId {
        let mut values = Vec::new();
        let mut value_symbols = Vec::new();
        let mut next_value: i64 = 0;
        let mut base_type = TypeId::INT; // Default base type

        // Check for base type specification
        let has_explicit_base = node
            .children()
            .any(|child| child.kind() == SyntaxKind::TypeRef);
        if let Some(type_ref) = node.children().find(|n| n.kind() == SyntaxKind::TypeRef) {
            base_type = self.resolve_type_from_ref(&type_ref);
        }

        // Collect enum values
        for child in node.children() {
            if child.kind() == SyntaxKind::EnumValue {
                if let Some((value_name, range)) = name_from_node(&child) {
                    self.validate_identifier(
                        &value_name,
                        range,
                        self.table.dialect().is_codesys()
                            && is_contextual_keyword_name(&value_name),
                    );
                    // Check for explicit value assignment
                    let value = self.extract_enum_value(&child).unwrap_or(next_value);
                    values.push((value_name.clone(), value));
                    value_symbols.push((value_name, value, range));
                    next_value = value + 1;
                }
            } else if child.kind() == SyntaxKind::Name {
                // Simple enum value without EnumValue wrapper
                if let Some((value_name, range)) = name_from_node(&child) {
                    self.validate_identifier(
                        &value_name,
                        range,
                        self.table.dialect().is_codesys()
                            && is_contextual_keyword_name(&value_name),
                    );
                    values.push((value_name.clone(), next_value));
                    value_symbols.push((value_name, next_value, range));
                    next_value += 1;
                }
            }
        }

        self.check_enum_value_ranges(base_type, &value_symbols);
        let type_id = if has_explicit_base {
            self.table
                .register_named_value_type(name, base_type, values)
        } else {
            self.table.register_enum_type(name, base_type, values)
        };
        // `{attribute 'to_string'}` before the `TYPE` keyword (specification 07 §2.7).
        if node
            .ancestors()
            .find(|ancestor| ancestor.kind() == SyntaxKind::TypeDecl)
            .is_some_and(|block| declares_attribute(&block, "to_string"))
        {
            self.table.mark_named_text_type(type_id);
        }
        for (value_name, value, range) in value_symbols {
            let mut symbol = Symbol::new(
                SymbolId::UNKNOWN,
                value_name,
                SymbolKind::EnumValue { value },
                type_id,
                range,
            );
            symbol.parent = self.current_parent();
            self.declare_symbol(symbol);
        }

        type_id
    }

    fn collect_imported_enum_type(&mut self, node: &SyntaxNode, name: SmolStr) -> TypeId {
        let mut values = Vec::new();
        let mut next_value: i64 = 0;
        let mut base_type = TypeId::INT;

        let has_explicit_base = node
            .children()
            .any(|child| child.kind() == SyntaxKind::TypeRef);
        if let Some(type_ref) = node.children().find(|n| n.kind() == SyntaxKind::TypeRef) {
            base_type = self.resolve_type_from_ref(&type_ref);
        }

        for child in node.children() {
            if child.kind() == SyntaxKind::EnumValue {
                if let Some((value_name, _range)) = name_from_node(&child) {
                    let value = self.extract_enum_value(&child).unwrap_or(next_value);
                    values.push((value_name, value));
                    next_value = value + 1;
                }
            } else if child.kind() == SyntaxKind::Name
                && let Some((value_name, _range)) = name_from_node(&child)
            {
                values.push((value_name, next_value));
                next_value += 1;
            }
        }

        if has_explicit_base {
            self.table
                .register_named_value_type(name, base_type, values)
        } else {
            self.table.register_enum_type(name, base_type, values)
        }
    }

    fn check_enum_value_ranges(&mut self, base_type: TypeId, values: &[(SmolStr, i64, TextRange)]) {
        let resolved = self.table.resolve_alias_type(base_type);
        let bounds = match self.table.type_by_id(resolved) {
            Some(Type::SInt) => Some((i64::from(i8::MIN), i64::from(i8::MAX))),
            Some(Type::Int) => Some((i64::from(i16::MIN), i64::from(i16::MAX))),
            Some(Type::DInt) => Some((i64::from(i32::MIN), i64::from(i32::MAX))),
            Some(Type::LInt) => Some((i64::MIN, i64::MAX)),
            Some(Type::USInt) => Some((0, i64::from(u8::MAX))),
            Some(Type::UInt) => Some((0, i64::from(u16::MAX))),
            Some(Type::UDInt) => Some((0, i64::from(u32::MAX))),
            Some(Type::ULInt) => Some((0, i64::MAX)),
            _ => None,
        };
        let Some((lower, upper)) = bounds else {
            return;
        };
        for (name, value, range) in values {
            if *value < lower || *value > upper {
                self.diagnostics.error(
                    DiagnosticCode::OutOfRange,
                    *range,
                    format!(
                        "named value '{}'={} is outside base type range {}..{}",
                        name, value, lower, upper
                    ),
                );
            }
        }
    }

    pub(super) fn extract_enum_value(&mut self, node: &SyntaxNode) -> Option<i64> {
        let expr = node
            .children()
            .find(|child| is_expression_kind(child.kind()))?;
        let scopes = scope_chain_for_node(node);
        self.eval_int_expr_in_scope(&expr, &scopes)
    }

    pub(super) fn resolve_type_from_ref(&mut self, node: &SyntaxNode) -> TypeId {
        // Handle array types
        if let Some(array_node) = node.children().find(|n| n.kind() == SyntaxKind::ArrayType) {
            return self.collect_array_type(&array_node);
        }

        // Handle pointer types
        if let Some(pointer_node) = node
            .children()
            .find(|n| n.kind() == SyntaxKind::PointerType)
            && let Some(inner_ref) = pointer_node
                .children()
                .find(|n| n.kind() == SyntaxKind::TypeRef)
        {
            let target = self.resolve_type_from_ref(&inner_ref);
            return self.table.register_pointer_type(target);
        }

        // Handle reference types
        if let Some(ref_node) = node
            .children()
            .find(|n| n.kind() == SyntaxKind::ReferenceType)
            && let Some(inner_ref) = ref_node
                .children()
                .find(|n| n.kind() == SyntaxKind::TypeRef)
        {
            let target = self.resolve_type_from_ref(&inner_ref);
            return self.table.register_reference_type(target);
        }

        // Handle string types with length
        if let Some(string_node) = node.children().find(|n| n.kind() == SyntaxKind::StringType) {
            return self.collect_string_type(&string_node);
        }

        // CODESYS's system type `__SYSTEM.ExceptionCode` (specification 06 §15); another
        // `__SYSTEM` name is no type, which the type check reports.
        if let Some(system_name) = node.children().find(|n| n.kind() == SyntaxKind::SystemName) {
            return system_name
                .descendants_with_tokens()
                .filter_map(|element| element.into_token())
                .find(|token| token.kind() == SyntaxKind::Ident)
                .and_then(|name| crate::symbols::system_type_name(name.text()))
                .and_then(|type_name| self.table.lookup_registered_type_name(type_name))
                .unwrap_or(TypeId::UNKNOWN);
        }

        let subrange_node = node.children().find(|n| n.kind() == SyntaxKind::Subrange);

        // Handle simple type name
        if let Some((parts, range)) = type_path_from_type_ref(node) {
            let names: Vec<SmolStr> = parts.iter().map(|(name, _)| name.clone()).collect();
            let qualified_name = qualified_name_string(&names);
            let type_id = self.resolve_type_path_at(&names, Some(range));
            if type_id == TypeId::UNKNOWN
                && !self
                    .diagnosed_project_type_import_failures
                    .contains(&qualified_name)
            {
                self.pending_types.push(PendingType {
                    name: qualified_name,
                    range,
                    scope_id: self.table.current_scope(),
                    header_of: None,
                });
            }
            if let Some(subrange) = subrange_node {
                return self.collect_subrange_type(type_id, &subrange);
            }
            return type_id;
        }

        TypeId::UNKNOWN
    }

    pub(super) fn collect_array_type(&mut self, node: &SyntaxNode) -> TypeId {
        let mut dimensions = Vec::new();
        let mut element_type = TypeId::UNKNOWN;
        let subranges: Vec<_> = node
            .children()
            .filter(|n| n.kind() == SyntaxKind::Subrange)
            .collect();

        // Collect dimensions from Subrange children
        for subrange in &subranges {
            if let Some((lower, upper)) = self.extract_subrange(subrange) {
                dimensions.push((lower, upper));
            }
        }

        // Get element type from TypeRef child
        if let Some(type_ref) = node.children().find(|n| n.kind() == SyntaxKind::TypeRef) {
            element_type = self.resolve_type_from_ref(&type_ref);
        }

        if dimensions.is_empty() {
            // Single dimension without subrange, assume 0..MAX
            dimensions.push((0, i64::MAX));
        }

        self.validate_array_wildcard_usage(node, &subranges, &dimensions);

        self.table.register_array_type(element_type, dimensions)
    }

    pub(super) fn extract_subrange(&mut self, node: &SyntaxNode) -> Option<(i64, i64)> {
        if subrange_is_exact_wildcard(node) || subrange_contains_star(node) {
            return Some((0, i64::MAX));
        }
        let mut values = Vec::new();
        let scopes = scope_chain_for_node(node);
        for child in node.children().filter(|n| is_expression_kind(n.kind())) {
            // Declaration-size context: bounds may name plain
            // initializer-backed variables (docs/IEC_DEVIATIONS.md DEV-033).
            let value = self.eval_declared_size_expr_in_scope(&child, &scopes)?;
            values.push(value);
        }
        if values.len() >= 2 {
            if values[0] > values[1] {
                self.diagnostics.error(
                    DiagnosticCode::OutOfRange,
                    node.text_range(),
                    "array dimension lower bound must not exceed upper bound",
                );
                None
            } else {
                Some((values[0], values[1]))
            }
        } else if values.len() == 1 {
            Some((0, values[0]))
        } else {
            None
        }
    }

    fn validate_array_wildcard_usage(
        &mut self,
        node: &SyntaxNode,
        subranges: &[SyntaxNode],
        dimensions: &[(i64, i64)],
    ) {
        let contains_star = subranges.iter().any(subrange_contains_star);
        if !contains_star {
            return;
        }

        let wildcard_dims = subranges
            .iter()
            .filter(|subrange| subrange_is_exact_wildcard(subrange))
            .count();

        let allowed_context = node
            .ancestors()
            .find(|ancestor| ancestor.kind() == SyntaxKind::VarBlock)
            .is_some_and(|block| {
                matches!(
                    var_qualifier_from_block(&block),
                    VarQualifier::Input | VarQualifier::Output | VarQualifier::InOut
                )
            });

        if !allowed_context {
            self.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                node.text_range(),
                "ARRAY[*] array wildcard '*' is only allowed in VAR_INPUT, VAR_OUTPUT, or VAR_IN_OUT declarations",
            );
        }

        let exact_wildcard_dims = dimensions.iter().filter(|dim| dim.is_wildcard()).count();
        if subranges.len() != 1 || wildcard_dims != 1 || exact_wildcard_dims != 1 {
            self.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                node.text_range(),
                "ARRAY[*] wildcard form requires exactly one wildcard dimension",
            );
        }
    }

    pub(super) fn collect_string_type(&mut self, node: &SyntaxNode) -> TypeId {
        // Check if it's STRING or WSTRING
        let is_wstring = node
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .any(|t| t.kind() == SyntaxKind::KwWString);

        // Look for length specification: 1 to 65,535 (IEC 61131-3 Ed.3 §6.4.2.2).
        if let Some(expr) = node.children().find(|n| is_expression_kind(n.kind())) {
            let scopes = scope_chain_for_node(node);
            // A declaration size: under the CODESYS profile the length may name a plain variable's
            // initial value (docs/IEC_DEVIATIONS.md DEV-033).
            match self.try_eval_declared_size_expr_in_scope(&expr, &scopes) {
                Ok(Some(value)) => match checked_string_length(value) {
                    Ok(len) => return self.table.register_string_type(is_wstring, len),
                    Err(error) => self.diagnostics.error(
                        DiagnosticCode::OutOfRange,
                        expr.text_range(),
                        error.message(),
                    ),
                },
                Ok(None) => self.diagnostics.error(
                    DiagnosticCode::TypeMismatch,
                    expr.text_range(),
                    "string length must be a constant expression",
                ),
                Err(err) => self.report_const_eval_error(err, expr.text_range()),
            }
        }

        // No length specified, return default STRING or WSTRING
        if is_wstring {
            TypeId::WSTRING
        } else {
            TypeId::STRING
        }
    }

    pub(super) fn collect_subrange_type(&mut self, base_type: TypeId, node: &SyntaxNode) -> TypeId {
        let mut resolved_base = self.table.resolve_alias_type(base_type);
        if let Some(Type::Subrange { base, .. }) = self.table.type_by_id(resolved_base) {
            resolved_base = *base;
        }

        let Some(base) = self.table.type_by_id(resolved_base) else {
            return base_type;
        };

        if !base.is_integer() {
            self.diagnostics.error(
                DiagnosticCode::TypeMismatch,
                node.text_range(),
                "subrange base type must be an integer type",
            );
            return base_type;
        }

        let Some((lower, upper)) = self.extract_subrange_bounds(node) else {
            return base_type;
        };

        self.table
            .register_subrange_type(resolved_base, lower, upper)
    }

    pub(super) fn extract_subrange_bounds(&mut self, node: &SyntaxNode) -> Option<(i64, i64)> {
        let scopes = scope_chain_for_node(node);
        let mut values = Vec::new();
        for child in node.children().filter(|n| is_expression_kind(n.kind())) {
            match self.try_eval_optional_int_expr_in_scope(&child, &scopes) {
                Ok(Some(value)) => values.push(value),
                Ok(None) => {
                    self.diagnostics.error(
                        DiagnosticCode::TypeMismatch,
                        child.text_range(),
                        "subrange bounds must be constant expressions",
                    );
                    return None;
                }
                Err(err) => {
                    let mutable_name = match &err {
                        ConstEvalError::UndefinedName(name)
                            if self
                                .table
                                .resolve(name.as_str(), self.table.current_scope())
                                .is_some() =>
                        {
                            Some(name)
                        }
                        _ => None,
                    };
                    if let Some(name) = mutable_name {
                        self.diagnostics.error(
                            DiagnosticCode::InvalidOperation,
                            child.text_range(),
                            format!("subrange bound '{name}' must be a constant expression"),
                        );
                    } else {
                        self.report_const_eval_error(err, child.text_range());
                    }
                    return None;
                }
            }
        }

        if values.len() != 2 {
            self.diagnostics.error(
                DiagnosticCode::TypeMismatch,
                node.text_range(),
                "subrange requires lower and upper bounds",
            );
            return None;
        }

        let lower = values[0];
        let upper = values[1];
        if lower > upper {
            self.diagnostics.error(
                DiagnosticCode::OutOfRange,
                node.text_range(),
                "subrange lower bound must not exceed upper bound",
            );
            return None;
        }

        Some((lower, upper))
    }

    pub(super) fn resolve_type_path_at(
        &mut self,
        parts: &[SmolStr],
        range: Option<TextRange>,
    ) -> TypeId {
        resolved_type_id(self.resolve_type_path_outcome(parts, range))
    }

    fn resolve_type_path_outcome(
        &mut self,
        parts: &[SmolStr],
        range: Option<TextRange>,
    ) -> SemanticOutcome<TypeId> {
        if parts.is_empty() {
            return SemanticOutcome::Unknown { name: None, range };
        }
        if parts.len() == 1 {
            let scoped_outcome = self.resolve_type_in_scope_outcome(
                parts[0].as_str(),
                self.table.current_scope(),
                range,
            );
            match scoped_outcome.clone() {
                SemanticOutcome::Resolved(type_id) => {
                    if let SemanticOutcome::Resolved(symbol_id) = self
                        .resolve_symbol_in_scope_outcome(
                            parts[0].as_str(),
                            self.table.current_scope(),
                            range,
                        )
                    {
                        self.refuse_internal_type_outside(symbol_id, range);
                    }
                    return SemanticOutcome::Resolved(type_id);
                }
                SemanticOutcome::Unknown { .. } => {
                    return self.resolve_project_type_path_outcome(parts, range);
                }
                SemanticOutcome::WrongKind { .. } => {
                    if let Some(type_id) = self.table.lookup_registered_type_name(parts[0].as_str())
                    {
                        return SemanticOutcome::Resolved(type_id);
                    }
                    match self.resolve_project_type_path_outcome(parts, range) {
                        SemanticOutcome::Unknown { .. } => return scoped_outcome,
                        outcome => return outcome,
                    }
                }
                outcome => return outcome,
            }
        }

        let current_namespace = self.current_namespace_path();
        for prefix_len in (0..=current_namespace.len()).rev() {
            let mut candidate = current_namespace[..prefix_len].to_vec();
            candidate.extend_from_slice(parts);
            let symbol_id = self.table.resolve_qualified(&candidate);
            if let Some(symbol) = symbol_id.and_then(|id| self.table.get(id)) {
                if symbol.is_type() {
                    let (symbol_id, type_id) = (symbol.id, symbol.type_id);
                    self.refuse_internal_type_outside(symbol_id, range);
                    return SemanticOutcome::Resolved(type_id);
                }
                return SemanticOutcome::WrongKind {
                    symbol_id: symbol.id,
                    expected: SemanticRole::Type,
                    actual: collector_semantic_role_for_symbol(symbol),
                    range,
                };
            }
        }
        self.resolve_project_type_path_outcome(parts, range)
    }

    fn resolve_type_in_scope_outcome(
        &self,
        name: &str,
        scope_id: ScopeId,
        range: Option<TextRange>,
    ) -> SemanticOutcome<TypeId> {
        if let Some(id) = TypeId::from_builtin_name(name) {
            return SemanticOutcome::Resolved(id);
        }

        match self.resolve_symbol_in_scope_outcome(name, scope_id, range) {
            SemanticOutcome::Resolved(symbol_id) => {
                let Some(symbol) = self.table.get(symbol_id) else {
                    return SemanticOutcome::InvariantViolation {
                        message: SmolStr::new("resolved symbol is missing from table"),
                        range,
                    };
                };
                if symbol.is_type() {
                    SemanticOutcome::Resolved(symbol.type_id)
                } else {
                    SemanticOutcome::WrongKind {
                        symbol_id,
                        expected: SemanticRole::Type,
                        actual: collector_semantic_role_for_symbol(symbol),
                        range,
                    }
                }
            }
            SemanticOutcome::Unknown { .. } => {
                if let Some(id) = self.table.lookup_registered_type_name(name) {
                    SemanticOutcome::Resolved(id)
                } else {
                    SemanticOutcome::Unknown {
                        name: QualifiedName::new(vec![SmolStr::new(name)]),
                        range,
                    }
                }
            }
            SemanticOutcome::Ambiguous { name, range } => {
                SemanticOutcome::Ambiguous { name, range }
            }
            SemanticOutcome::WrongKind {
                symbol_id,
                expected,
                actual,
                range,
            } => SemanticOutcome::WrongKind {
                symbol_id,
                expected,
                actual,
                range,
            },
            SemanticOutcome::SuppressedCascade { primary, range } => {
                SemanticOutcome::SuppressedCascade { primary, range }
            }
            SemanticOutcome::InvariantViolation { message, range } => {
                SemanticOutcome::InvariantViolation { message, range }
            }
        }
    }

    fn resolve_symbol_in_scope_outcome(
        &self,
        name: &str,
        scope_id: ScopeId,
        range: Option<TextRange>,
    ) -> SemanticOutcome<SymbolId> {
        let mut current = Some(scope_id);
        while let Some(current_scope) = current {
            let Some(scope) = self.table.get_scope(current_scope) else {
                break;
            };
            if let Some(symbol_id) = scope.lookup_local(name) {
                return SemanticOutcome::Resolved(symbol_id);
            }
            match self.table.resolve_using_in_scope(scope, name) {
                UsingResolution::Single(symbol_id) => {
                    return SemanticOutcome::Resolved(symbol_id);
                }
                UsingResolution::Ambiguous => {
                    return SemanticOutcome::Ambiguous {
                        name: QualifiedName::new(vec![SmolStr::new(name)])
                            .expect("single-part qualified name"),
                        range,
                    };
                }
                UsingResolution::None => {}
            }
            current = scope.parent;
        }

        SemanticOutcome::Unknown {
            name: QualifiedName::new(vec![SmolStr::new(name)]),
            range,
        }
    }

    fn project_type_candidates(&self, parts: &[SmolStr]) -> Vec<SmolStr> {
        if parts.is_empty() {
            return Vec::new();
        }
        if parts.len() > 1 {
            return vec![qualified_name_string(parts)];
        }

        let name = parts[0].clone();
        let mut candidates = Vec::new();
        candidates.push(name.clone());

        let current_namespace = self.current_namespace_path();
        for prefix_len in (1..=current_namespace.len()).rev() {
            let qualified = qualify_name(&current_namespace[..prefix_len], &name);
            if !candidates.contains(&qualified) {
                candidates.push(qualified);
            }
        }

        let mut scope_id = Some(self.table.current_scope());
        while let Some(current) = scope_id {
            let Some(scope) = self.table.get_scope(current) else {
                break;
            };
            for using in &scope.using_directives {
                let mut qualified = using.path.clone();
                qualified.push(name.clone());
                let qualified = qualified_name_string(&qualified);
                if !candidates.contains(&qualified) {
                    candidates.push(qualified);
                }
            }
            scope_id = scope.parent;
        }

        candidates
    }

    pub(super) fn resolve_pending_types(&mut self) {
        let pending = std::mem::take(&mut self.pending_types);
        resolve_pending_types_with_table(&self.table, pending, &mut self.diagnostics);
    }

    pub(super) fn register_type_names(&mut self, node: &SyntaxNode, namespace: &[SmolStr]) {
        for child in node.children() {
            if child.kind() == SyntaxKind::Name
                && let Some((name, _)) = name_from_node(&child)
            {
                let qualified = qualify_name(namespace, &name);
                self.table.register_type(
                    qualified.clone(),
                    Type::Alias {
                        name: qualified,
                        target: TypeId::UNKNOWN,
                    },
                );
            }
        }
    }

    pub(super) fn return_type_from_node(&mut self, node: &SyntaxNode) -> Option<TypeId> {
        node.children()
            .find(|n| n.kind() == SyntaxKind::TypeRef)
            .map(|type_ref| self.resolve_type_from_ref(&type_ref))
    }

    /// Reports a `FUNCTION ... : VOID` declaration unless the project uses the CODESYS profile.
    /// A function declares the data type of its result (IEC 61131-3 Ed.3 §6.6.1.2) and IEC knows
    /// no `VOID` data type (§6.3); CODESYS reads the declaration as a function without a result
    /// (docs/IEC_DEVIATIONS.md DEV-043). The declared type stays what the source says, so the
    /// error is the report's only effect: the compile fails on it either way.
    pub(super) fn reject_iec_void_function_return(
        &mut self,
        node: &SyntaxNode,
        return_type: TypeId,
    ) {
        if return_type != TypeId::VOID || self.table.dialect().is_codesys() {
            return;
        }
        if let Some(type_ref) = node.children().find(|n| n.kind() == SyntaxKind::TypeRef) {
            self.diagnostics.error(
                DiagnosticCode::InvalidReturnType,
                type_ref.text_range(),
                "the VOID return type is a CODESYS-profile extension",
            );
        }
    }

    pub(super) fn property_accessors(&self, node: &SyntaxNode) -> (bool, bool) {
        let mut has_get = false;
        let mut has_set = false;
        for child in node.children() {
            match child.kind() {
                SyntaxKind::PropertyGet => has_get = true,
                SyntaxKind::PropertySet => has_set = true,
                _ => {}
            }
        }
        (has_get, has_set)
    }
}

fn split_imported_type_name(qualified_name: &SmolStr) -> Option<(SmolStr, Vec<SmolStr>)> {
    let parts: Vec<SmolStr> = qualified_name
        .split('.')
        .filter(|part| !part.is_empty())
        .map(SmolStr::new)
        .collect();
    let leaf = parts.last()?.clone();
    let namespace = parts[..parts.len().saturating_sub(1)].to_vec();
    Some((leaf, namespace))
}

fn resolved_type_id(outcome: SemanticOutcome<TypeId>) -> TypeId {
    match outcome {
        SemanticOutcome::Resolved(type_id) => type_id,
        _ => LEGACY_UNKNOWN_TYPE_ID,
    }
}

fn qualified_name_from_parts(parts: &[SmolStr]) -> Option<QualifiedName> {
    QualifiedName::new(parts.to_vec())
}

fn collector_semantic_role_for_symbol(symbol: &Symbol) -> SemanticRole {
    match symbol.kind {
        SymbolKind::Namespace => SemanticRole::Namespace,
        SymbolKind::Function { .. } | SymbolKind::Method { .. } => SemanticRole::Callable,
        SymbolKind::Type
        | SymbolKind::FunctionBlock
        | SymbolKind::Class
        | SymbolKind::Interface => SemanticRole::Type,
        SymbolKind::Program
        | SymbolKind::Configuration
        | SymbolKind::Resource
        | SymbolKind::Task
        | SymbolKind::ProgramInstance => SemanticRole::ScopeOwner,
        _ => SemanticRole::Value,
    }
}

fn subrange_is_exact_wildcard(node: &SyntaxNode) -> bool {
    let token_kinds: Vec<_> = node
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .filter(|token| !token.kind().is_trivia())
        .map(|token| token.kind())
        .collect();
    token_kinds == [SyntaxKind::Star]
}

fn subrange_contains_star(node: &SyntaxNode) -> bool {
    node.descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .any(|token| token.kind() == SyntaxKind::Star)
}

pub(super) fn relative_address_bit_interval(
    address: &str,
    bit_width: u128,
) -> Option<(u128, u128)> {
    let address = address.strip_prefix('%')?;
    let (unit, offset) = address.split_at_checked(1)?;
    if !matches!(
        unit,
        "X" | "x" | "B" | "b" | "W" | "w" | "D" | "d" | "L" | "l"
    ) {
        return None;
    }
    let (byte, bit) = match offset.split_once('.') {
        Some((byte, bit)) if unit.eq_ignore_ascii_case("X") => {
            let bit = bit.parse::<u8>().ok()?;
            if bit > 7 {
                return None;
            }
            (byte.parse::<u128>().ok()?, u128::from(bit))
        }
        Some(_) => return None,
        None => (offset.parse::<u128>().ok()?, 0),
    };
    let start = byte.checked_mul(8)?.checked_add(bit)?;
    let end = start.checked_add(bit_width)?;
    Some((start, end))
}
