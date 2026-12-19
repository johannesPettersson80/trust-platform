//! Specification 53 §7. Compare a single activation boundary without authorizing export.

use serde::Serialize;

use crate::{
    Application, Area, Deployment, Event, EventKind, Evidence, Inventory, Micros, Partition,
};

const SCAN_NS: u64 = 50_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Incomplete,
    Incompatible,
    Consistent,
}

#[derive(Debug, Serialize)]
pub struct Finding {
    pub field: String,
    pub code: &'static str,
    pub status: Status,
}

/// Consistency concerns the supplied schedule facts alone. This is never an export permit.
#[derive(Debug, Serialize)]
pub struct Schedule {
    pub status: Status,
    pub findings: Vec<Finding>,
}

/// An engineering preview. Even a consistent schedule leaves body and target
/// qualification outstanding. Only the assessment can construct this summary.
#[derive(Debug, Serialize)]
pub struct Preview<'a> {
    status: Status,
    issues: Vec<&'static str>,
    application: &'a Application,
    deployment: Option<&'a Deployment>,
    target: Option<&'a Inventory>,
    pub schedule: Schedule,
}

impl<'a> Preview<'a> {
    #[must_use]
    pub fn new(
        application: &'a Application,
        deployment: Option<&'a Deployment>,
        target: Option<&'a Inventory>,
    ) -> Self {
        let schedule = assess_schedule(application, deployment, target);
        let status = if target.is_some() && schedule.status == Status::Incompatible {
            Status::Incompatible
        } else {
            Status::Incomplete
        };
        let issues = if target.is_none() {
            vec!["missing_target"]
        } else {
            schedule.findings.iter().map(|issue| issue.code).collect()
        };
        Self {
            status,
            issues,
            application,
            deployment,
            target,
            schedule,
        }
    }
}

/// Check the source even without a target, so the preview can identify competing work.
#[must_use]
pub fn assess_schedule(
    app: &Application,
    deployment: Option<&Deployment>,
    target: Option<&Inventory>,
) -> Schedule {
    let mut report = Schedule {
        status: Status::Consistent,
        findings: Vec::new(),
    };
    report.source(app, deployment);
    if let Some(target) = target {
        report.inventory(app, target);
    } else {
        report.missing("target", "missing_target");
    }
    report
}

impl Schedule {
    fn missing(&mut self, field: &str, code: &'static str) {
        if self.status == Status::Consistent {
            self.status = Status::Incomplete;
        }
        self.findings.push(Finding {
            field: field.into(),
            code,
            status: Status::Incomplete,
        });
    }

    fn reject(&mut self, field: &str, code: &'static str) {
        self.status = Status::Incompatible;
        self.findings.push(Finding {
            field: field.into(),
            code,
            status: Status::Incompatible,
        });
    }

    fn check(&mut self, field: &str, matches: Option<bool>, mismatch: &'static str) {
        match matches {
            None => self.missing(field, "missing_observation"),
            Some(false) => self.reject(field, mismatch),
            Some(true) => {}
        }
    }

    fn source(&mut self, app: &Application, deployment: Option<&Deployment>) {
        match app.tasks.len() {
            0 => self.reject("application.tasks", "no_periodic_task"),
            1 => {}
            _ => self.reject("application.tasks", "competing_tasks"),
        }
        for (index, task) in app.tasks.iter().enumerate() {
            let field = format!("application.tasks[{index}]");
            if task.single.is_some() {
                self.reject(&field, "single_trigger");
            }
            if task.interval_ns != SCAN_NS {
                self.reject(&field, "task_period_mismatch");
            }
            if task.programs.is_empty() {
                self.reject(&field, "no_program_calls");
            }
            if !task.blocks.is_empty() {
                self.reject(&field, "separate_block_activation");
            }
        }
        if !app.background.is_empty() {
            self.reject("application.background", "background_work");
        }
        let Some(settings) = deployment else {
            self.missing("deployment", "missing_runtime_settings");
            return;
        };
        if !app
            .resource
            .as_ref()
            .is_some_and(|name| name.eq_ignore_ascii_case(&settings.resource))
        {
            self.reject("deployment.resource", "resource_mismatch");
        }
        if settings.cycle_interval_ns != SCAN_NS {
            self.reject("deployment.cycle_interval_ns", "resource_scan_mismatch");
        }
        if settings.task_overrides.is_some() {
            self.reject("deployment.task_overrides", "task_override");
        }
    }

    fn inventory(&mut self, app: &Application, target: &Inventory) {
        if target.evidence == Evidence::Proposed {
            self.missing("target.evidence", "unconfirmed_proposal");
        }
        if target
            .observed_at
            .as_ref()
            .is_none_or(|at| at.trim().is_empty())
        {
            self.missing("target.observed_at", "missing_observation");
        }
        self.check(
            "target.template_sha256",
            target
                .template_sha256
                .as_ref()
                .map(|hash| hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit())),
            "invalid_template_digest",
        );
        for (field, actual, expected) in [
            ("target.engineering", &target.engineering, "V18 SP1"),
            (
                "target.cpu_order_number",
                &target.cpu_order_number,
                "6ES7512-1DM03-0AB0",
            ),
            (
                "target.configured_firmware",
                &target.configured_firmware,
                "V3.0",
            ),
        ] {
            self.check(
                field,
                actual.as_deref().map(|v| v == expected),
                "reference_mismatch",
            );
        }
        if let Some(event) = &target.event {
            self.event(event);
        } else {
            self.missing("target.event", "missing_event");
        }
        self.bindings(app, target);
    }

    fn event(&mut self, event: &Event) {
        self.check(
            "target.event.kind",
            event.kind.map(|v| v == EventKind::CyclicInterrupt),
            "wrong_event_kind",
        );
        self.check(
            "target.event.ob_number",
            event.ob_number.map(|v| v > 1),
            "invalid_interrupt_ob",
        );
        self.check(
            "target.event.interval_us",
            event.interval_us.map(|v| v == Micros(SCAN_NS / 1000)),
            "event_period_mismatch",
        );
        if event.phase_us.is_none() {
            self.missing("target.event.phase_us", "missing_observation");
        } else if let (Some(phase), Some(period)) = (event.phase_us, event.interval_us)
            && phase.0 >= period.0
        {
            self.reject("target.event.phase_us", "phase_out_of_range");
        }
        self.check(
            "target.event.priority_class",
            event.priority_class.map(|v| v.0 > 0),
            "invalid_priority_class",
        );
        self.check(
            "target.event.partition",
            event.partition.map(|v| v != Partition(0)),
            "automatic_partition",
        );
        for (field, actual, expected, code) in [
            (
                "class_confirmed",
                event.class_confirmed,
                true,
                "unconfirmed_priority_class",
            ),
            (
                "dedicated_partition",
                event.dedicated_partition,
                true,
                "partition_not_dedicated",
            ),
            (
                "inputs_before",
                event.inputs_before,
                true,
                "input_transfer_mismatch",
            ),
            (
                "outputs_after",
                event.outputs_after,
                true,
                "output_transfer_mismatch",
            ),
            (
                "exclusive_owner",
                event.exclusive_owner,
                true,
                "ownership_conflict",
            ),
            ("ob1_calls", event.ob1_calls, false, "additional_ob1_caller"),
            (
                "shared_effects",
                event.shared_effects,
                false,
                "shared_effects",
            ),
        ] {
            self.check(
                &format!("target.event.{field}"),
                actual.map(|v| v == expected),
                code,
            );
        }
    }

    fn bindings(&mut self, app: &Application, target: &Inventory) {
        let Some(links) = &target.bindings else {
            self.missing("target.bindings", "missing_bindings");
            return;
        };
        let mut mapped = std::collections::BTreeMap::new();
        for link in links {
            if mapped.insert(&link.path, link).is_some() {
                self.reject(&link.path, "duplicate_binding");
            }
        }
        let partition = target.event.as_ref().and_then(|event| event.partition);
        for source in &app.bindings {
            if source.area == Area::Memory {
                self.reject(&source.path, "marker_outside_partition");
                continue;
            }
            let Some(link) = mapped.remove(&source.path) else {
                self.missing(&source.path, "unbound_io");
                continue;
            };
            self.check(
                &format!("{}.address", source.path),
                link.address.as_ref().map(|v| v == &source.address),
                "address_mismatch",
            );
            if link.partition.is_none() {
                self.missing(&format!("{}.partition", source.path), "missing_observation");
            } else if partition.is_some() && partition != link.partition {
                self.reject(&source.path, "partition_mismatch");
            }
        }
        for path in mapped.keys() {
            self.reject(path, "unexpected_binding");
        }
    }
}
