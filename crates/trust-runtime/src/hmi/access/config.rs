//! `[runtime.web.hmi]` (specification 39, §12.8): users, session times and the write policy.

use std::time::Duration;

use serde::Deserialize;
use smol_str::SmolStr;

use super::password::PasswordHash;
use crate::config::choices::Choice;
use crate::hmi::member_paths::{MemberPath, PathSegment};
use crate::security::AccessRole;

/// The section as written.
#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HmiSection {
    /// Minutes without a command or interaction before an HMI session ends. At least 1.
    /// Absent: `15`.
    pub idle_minutes: Option<u64>,
    /// Hours after which an HMI session ends whatever its activity. At least 1. Absent: `12`.
    pub session_hours: Option<u64>,
    /// The users who may log in to the runtime HMI. Write one `[[runtime.web.hmi.user]]` table per
    /// user. Absent: nobody can log in, so the display accepts no command.
    #[serde(default)]
    pub user: Vec<UserSection>,
    /// The write policy of the runtime HMI: one rule per point, or per `path.*` group of points. A
    /// point that no rule covers cannot be written. The most specific rule applies: an exact path
    /// first, then the longest `path.*`.
    #[serde(default)]
    pub write: Vec<WriteSection>,
}

/// A user as written.
#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UserSection {
    /// The name the user logs in with. Not empty; two users may not have the same name, ignoring
    /// case.
    pub name: String,
    /// What the user may do. An `engineer` may do whatever an `operator` may.
    #[schemars(extend("oneOf" = crate::config::choices::one_of(&USER_ROLES)))]
    pub role: String,
    /// The hash of the password, written `pbkdf2-sha256:<iterations>:<salt>:<hash>` and made by
    /// `trust-runtime hmi-password`. Never write the password itself.
    pub password: String,
}

/// A write-policy entry as written.
#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WriteSection {
    /// The point that the rule covers: a runtime instance path such as `Loop.Setpoint`, or
    /// `Loop.Tuning.*` for every member below it. Identifiers are not case-sensitive.
    pub path: String,
    /// The lowest role that may write the point.
    #[schemars(extend("oneOf" = crate::config::choices::one_of(&WRITE_ROLES)))]
    pub role: String,
    /// The lowest number that may be written. Must be a finite number, not above `max`. Absent: no
    /// lower limit.
    pub min: Option<f64>,
    /// The highest number that may be written. Must be a finite number. Absent: no upper limit.
    pub max: Option<f64>,
}

/// Users, session times and the write policy, checked.
#[derive(Debug, Clone, PartialEq)]
pub struct HmiAccessConfig {
    /// A session ends after this long without a command or interaction.
    pub idle: Duration,
    /// A session ends after this long in any case.
    pub session: Duration,
    /// Who may log in.
    pub users: Vec<HmiUser>,
    /// What may be written; nothing else may (deny by default).
    pub write: Vec<WriteRule>,
}

impl Default for HmiAccessConfig {
    fn default() -> Self {
        Self {
            idle: Duration::from_secs(15 * 60),
            session: Duration::from_secs(12 * 60 * 60),
            users: Vec::new(),
            write: Vec::new(),
        }
    }
}

/// A user who may log in to the runtime HMI.
#[derive(Debug, Clone, PartialEq)]
pub struct HmiUser {
    /// The name the user logs in with.
    pub name: SmolStr,
    /// What the user may do.
    pub role: AccessRole,
    /// The stored password hash.
    pub password: PasswordHash,
}

/// One entry of the write policy.
#[derive(Debug, Clone, PartialEq)]
pub struct WriteRule {
    /// The point, or the point whose members the rule covers.
    pub path: MemberPath,
    /// `path.*`: every member below the path, not the path itself.
    pub below: bool,
    /// The lowest role that may write.
    pub role: AccessRole,
    /// The lowest number that may be written.
    pub min: Option<f64>,
    /// The highest number that may be written.
    pub max: Option<f64>,
}

impl WriteRule {
    /// Whether the rule covers a point; identifiers compare without regard to case.
    pub fn covers(&self, path: &MemberPath) -> bool {
        let rule = &self.path;
        let longer = if self.below {
            path.segments.len() > rule.segments.len()
        } else {
            path.segments.len() == rule.segments.len()
        };
        longer
            && crate::hmi::remote_values::qualified_key(&path.root)
                == crate::hmi::remote_values::qualified_key(&rule.root)
            && rule
                .segments
                .iter()
                .zip(&path.segments)
                .all(|(wanted, step)| same_step(wanted, step))
    }
}

fn same_step(left: &PathSegment, right: &PathSegment) -> bool {
    match (left, right) {
        (PathSegment::Field(left), PathSegment::Field(right)) => left.eq_ignore_ascii_case(right),
        (PathSegment::Index(left), PathSegment::Index(right)) => left == right,
        _ => false,
    }
}

const KEY: &str = "runtime.web.hmi";

/// The roles of a user of `[[runtime.web.hmi.user]]`, each with what it lets the user do, which
/// `user_role` takes.
pub(crate) const USER_ROLES: [Choice; 3] = [
    Choice::new("viewer", "Sees the pages and their values."),
    Choice::new(
        "operator",
        "Also uses the controls for an operator, and writes the points that an `operator` may \
         write.",
    ),
    Choice::new(
        "engineer",
        "Whatever an `operator` may, and what needs an engineer, such as writing the points that \
         only an `engineer` may write and changing settings.",
    ),
];

/// The roles of a rule of `[[runtime.web.hmi.write]]`, the lowest that may write its points, which
/// `write_role` takes.
pub(crate) const WRITE_ROLES: [Choice; 2] = [
    Choice::new(
        "operator",
        "An `operator` or an `engineer` may write the point.",
    ),
    Choice::new("engineer", "Only an `engineer` may write the point."),
];

/// The role of a user, read as `AccessRole::parse` reads it: `viewer`, `operator` or `engineer`.
pub(crate) fn user_role(text: &str) -> Option<AccessRole> {
    AccessRole::parse(text).filter(|role| {
        matches!(
            role,
            AccessRole::Viewer | AccessRole::Operator | AccessRole::Engineer
        )
    })
}

/// The role of a write rule, read as `AccessRole::parse` reads it: `operator` or `engineer`.
pub(crate) fn write_role(text: &str) -> Option<AccessRole> {
    AccessRole::parse(text)
        .filter(|role| matches!(role, AccessRole::Operator | AccessRole::Engineer))
}

impl HmiAccessConfig {
    /// Checks the section; the error names the offending key.
    pub fn from_section(section: HmiSection) -> Result<Self, String> {
        let defaults = Self::default();
        let idle = match section.idle_minutes {
            Some(0) => return Err(format!("{KEY}.idle_minutes must be at least 1")),
            Some(minutes) => Duration::from_secs(minutes.saturating_mul(60)),
            None => defaults.idle,
        };
        let session = match section.session_hours {
            Some(0) => return Err(format!("{KEY}.session_hours must be at least 1")),
            Some(hours) => Duration::from_secs(hours.saturating_mul(60 * 60)),
            None => defaults.session,
        };
        let mut users: Vec<HmiUser> = Vec::with_capacity(section.user.len());
        for user in section.user {
            let name = user.name.trim();
            if name.is_empty() {
                return Err(format!("{KEY}.user.name must not be empty"));
            }
            if users
                .iter()
                .any(|known| known.name.eq_ignore_ascii_case(name))
            {
                return Err(format!("{KEY}.user \"{name}\" is listed twice"));
            }
            let role = user_role(&user.role).ok_or_else(|| {
                format!(
                    "{KEY}.user \"{name}\": role must be viewer, operator or engineer, not \"{}\"",
                    user.role
                )
            })?;
            let password = PasswordHash::parse(&user.password)
                .map_err(|error| format!("{KEY}.user \"{name}\": password: {error}"))?;
            users.push(HmiUser {
                name: SmolStr::new(name),
                role,
                password,
            });
        }
        let mut write = Vec::with_capacity(section.write.len());
        for rule in section.write {
            let text = rule.path.trim();
            let (prefix, below) = match text.strip_suffix(".*") {
                Some(prefix) => (prefix, true),
                None => (text, false),
            };
            let path = MemberPath::parse(prefix)
                .map_err(|error| format!("{KEY}.write.path \"{text}\": {error}"))?;
            let role = write_role(&rule.role).ok_or_else(|| {
                format!(
                    "{KEY}.write \"{text}\": role must be operator or engineer, not \"{}\"",
                    rule.role
                )
            })?;
            for (name, limit) in [("min", rule.min), ("max", rule.max)] {
                if limit.is_some_and(|limit| !limit.is_finite()) {
                    return Err(format!(
                        "{KEY}.write \"{text}\": {name} must be a finite number"
                    ));
                }
            }
            if let (Some(min), Some(max)) = (rule.min, rule.max)
                && min > max
            {
                return Err(format!(
                    "{KEY}.write \"{text}\": min {min} is above max {max}"
                ));
            }
            write.push(WriteRule {
                path,
                below,
                role,
                min: rule.min,
                max: rule.max,
            });
        }
        Ok(Self {
            idle,
            session,
            users,
            write,
        })
    }
}

/// The `[runtime.web.hmi]` part of a project's `runtime.toml`, for the editor's checks; a file
/// without the section has no users and no write policy.
pub fn hmi_access_from_runtime_toml(text: &str) -> Result<HmiAccessConfig, String> {
    let document: toml::Value =
        toml::from_str(text).map_err(|error| format!("runtime.toml: {error}"))?;
    let section = document
        .get("runtime")
        .and_then(|runtime| runtime.get("web"))
        .and_then(|web| web.get("hmi"));
    let section: HmiSection = match section {
        Some(section) => section
            .clone()
            .try_into()
            .map_err(|error| format!("{KEY}: {error}"))?,
        None => HmiSection::default(),
    };
    HmiAccessConfig::from_section(section)
}
