struct LoadedRuntime {
    bundle: Option<RuntimeBundle>,
    /// The program, compiled for this computer (specification 44 §8.8, NX-15); for a project
    /// without one, the program that does nothing ([`load_runtime_to_run`]).
    runtime: trust_runtime::CompiledRuntime,
    sources: SourceRegistry,
    ide_shell_mode: bool,
    /// Why the project holds no program, when `runtime` stands in for one.
    missing_program: Option<String>,
}

struct SimulationPlan {
    enabled: bool,
    time_scale: u32,
    warning: String,
    controller: Option<trust_runtime::simulation::SimulationController>,
}
