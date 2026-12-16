/// The dependencies of the project in `bundle_root`, resolved as the language server resolves
/// them, but offline (specification 14, "Intended usage split"): a `git` dependency comes from
/// the checkout that the language server keeps in `.trust-lsp/deps/git`, at its pinned or locked
/// commit, and nothing is cloned, fetched, checked out or written. Each must hold a `src/`
/// folder, whose sources the build compiles with the project's.
fn resolve_local_dependencies(bundle_root: &Path) -> anyhow::Result<Vec<ResolvedDependency>> {
    let manifest = load_project_dependency_file(bundle_root).with_context(|| {
        format!(
            "failed to load dependency manifest at {}",
            bundle_root.display()
        )
    })?;
    let (declared, mut issues) =
        dependencies::parse_project_dependencies(bundle_root, &manifest.dependencies);
    let settings = dependencies::DependencySettings::new(
        manifest.build.dependency_lockfile.as_deref(),
        manifest.build.dependencies_locked.unwrap_or(false),
        true,
    );
    let policy = dependencies::DependencyPolicy::new(
        manifest.dependency_policy.allowed_git_hosts,
        manifest.dependency_policy.allow_http.unwrap_or(false),
        manifest.dependency_policy.allow_ssh.unwrap_or(false),
    );
    let (packages, mut resolver_issues) =
        dependencies::resolve_manifest_dependencies(bundle_root, &declared, &settings, &policy);
    issues.append(&mut resolver_issues);
    if !issues.is_empty() {
        anyhow::bail!(unresolved_dependencies(bundle_root, &issues));
    }
    packages
        .into_iter()
        .map(|package| {
            let dependency_src = package.path.join("src");
            if !dependency_src.is_dir() {
                anyhow::bail!(
                    "dependency '{}' missing src/ directory: {}",
                    package.name,
                    dependency_src.display()
                );
            }
            Ok(ResolvedDependency {
                name: package.name,
                path: package.path,
            })
        })
        .collect()
}

/// Why the project's dependencies do not resolve: each issue with its code, and for a `git`
/// dependency that is not in the cache (`L007`) how to fetch it.
fn unresolved_dependencies(
    bundle_root: &Path,
    issues: &[dependencies::DependencyResolutionIssue],
) -> String {
    let mut message = String::from("the project's dependencies do not resolve:");
    for issue in issues {
        message.push_str(&format!("\n  {}: {}", issue.code, issue.message));
    }
    if issues.iter().any(|issue| issue.code == "L007") {
        message.push_str(&format!(
            "\nThe build takes a git dependency from the checkout that the language server keeps in \
             .trust-lsp/deps/git, and never fetches it: open the project in the editor, or run \
             `trust-lsp check --project {}`, then build again.",
            bundle_root.display()
        ));
    }
    message
}

fn load_project_dependency_file(root: &Path) -> anyhow::Result<ProjectDependencyFile> {
    let Some(path) = find_dependency_manifest(root) else {
        return Ok(ProjectDependencyFile::default());
    };
    let contents = fs::read_to_string(&path)
        .with_context(|| format!("failed to read dependency manifest {}", path.display()))?;
    let parsed = toml::from_str(&contents)
        .with_context(|| format!("failed to parse dependency manifest {}", path.display()))?;
    Ok(parsed)
}

fn find_dependency_manifest(root: &Path) -> Option<PathBuf> {
    PROJECT_SETTINGS_FILES
        .iter()
        .map(|name| root.join(name))
        .find(|path| path.is_file())
}
