/// The name of the POU `node` with the namespaces that enclose it, the outermost first, as the
/// program model names every POU. A namespace declared by a qualified name gives all its parts, so
/// the three forms of IEC 61131-3 Ed.3 Table 65 name a POU alike.
pub(crate) fn qualified_pou_name(node: &SyntaxNode) -> Result<SmolStr, CompileError> {
    let name_node = node
        .children()
        .find(|child| child.kind() == SyntaxKind::Name)
        .ok_or_else(|| CompileError::new("missing POU name"))?;
    Ok(namespace_qualified_name(node, &node_text(&name_node)))
}
