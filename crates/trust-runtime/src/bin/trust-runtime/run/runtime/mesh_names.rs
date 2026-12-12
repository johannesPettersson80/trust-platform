// The mesh names that take nothing in the runtime's log (specification 11, "A mesh name that takes
// nothing is warned about").

/// Logs the warning `mesh_name_unmatched` for each name of the enabled mesh `mesh`'s `publish` and
/// `subscribe` that takes nothing in `program`, read as the program starts: its image, which the
/// names are resolved through, stays as it is until a reload starts another program, which is
/// checked as it starts.
fn log_unmatched_mesh_names(
    mesh: &trust_runtime::config::MeshConfig,
    program: &trust_runtime::CompiledRuntime,
    logger: &RuntimeLogger,
) {
    if !mesh.enabled {
        return;
    }
    // A state whose tables do not read is refused as the program is admitted, before its start.
    let Ok(state) = program.snapshot() else {
        return;
    };
    for data in trust_runtime::mesh::unmatched_mesh_names(&state, &mesh.publish, &mesh.subscribe) {
        logger.log(
            LogLevel::Warn,
            trust_runtime::mesh::MESH_NAME_UNMATCHED_EVENT,
            data,
        );
    }
}
