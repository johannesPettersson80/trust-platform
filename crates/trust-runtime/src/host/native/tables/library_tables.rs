//! The tables of library code (specification 44 §8.11): the block families that the program has
//! instances of, their kinds and their instances (`FAMILIES`, `KINDS`, `INSTANCES`), and the system
//! families that their code calls (`NEEDS`, §5.15).

use std::collections::BTreeMap;

use trust_plc_decl::family::{Family, StagedBytes};
use trust_runtime_core::native::image::{
    FamilyRecord, ImageWriter, InstanceRecord, KindRecord, NeedRecord, StringPool, NONE,
};

use super::super::library_families::{ProgramFamily, SystemNeed};
use super::super::library_layer::FamilyFigures;
use super::super::NativeError;
use super::Sorted;

/// Writes the tables of `families`, each with what the linked module says of it; none without one.
///
/// # Errors
///
/// [`NativeError::Compile`] for a family whose queue no image can hold (specification 48 RU-96), and
/// [`NativeError::Image`] for an instance whose variable has no symbol.
pub(super) fn write(
    writer: &mut ImageWriter,
    pool: &mut StringPool,
    sorted: &Sorted,
    families: &[(ProgramFamily<'_>, FamilyFigures)],
) -> Result<(), NativeError> {
    if families.is_empty() {
        return Ok(());
    }
    let (records, kinds, instances) = records(pool, sorted, families)?;
    writer.table(&records, &[]);
    writer.table(&kinds, &[]);
    writer.table(&instances, &[]);
    let needs: Vec<NeedRecord> = needs(families)
        .into_iter()
        .map(|(name, version)| NeedRecord {
            name: pool.add(name),
            version,
        })
        .collect();
    if !needs.is_empty() {
        writer.table(&needs, &[]);
    }
    Ok(())
}

/// The system families that the code of `families` calls, in the order of their names, each with the
/// highest version that any of them needs: what a family needs for all its kinds, and what it needs for a
/// kind that the program has an instance of (specification 44 §5.15).
fn needs(families: &[(ProgramFamily<'_>, FamilyFigures)]) -> BTreeMap<&'static str, u32> {
    let mut needs = BTreeMap::new();
    for (family, _) in families {
        let counts = family.counts();
        let used = |need: &&SystemNeed| need.kind.is_none_or(|kind| counts[kind] > 0);
        for need in family.needs.iter().filter(used) {
            let version = needs.entry(need.system.name()).or_insert(need.version);
            *version = need.version.max(*version);
        }
    }
    needs
}

/// The records of the three tables, the kinds and the instances of each family after those of the
/// families before it.
type Records = (Vec<FamilyRecord>, Vec<KindRecord>, Vec<InstanceRecord>);

/// The records of `families`; the errors of [`write`].
fn records(
    pool: &mut StringPool,
    sorted: &Sorted,
    families: &[(ProgramFamily<'_>, FamilyFigures)],
) -> Result<Records, NativeError> {
    let (mut records, mut kinds, mut instances) = (Vec::new(), Vec::new(), Vec::new());
    for (index, (family, linked)) in (0_u32..).zip(families) {
        let declared = &family.declared.family;
        let queue_bytes = queue_bytes(declared, &family.counts()).ok_or_else(|| {
            family.refusal(
                "its staging queue passes 4 GiB for the program's instances (specification 48 RU-96)",
            )
        })?;
        records.push(FamilyRecord {
            library: pool.add(family.library),
            name: pool.add(&declared.name),
            version: declared.version,
            converts_from: declared.converts_from.unwrap_or(NONE),
            shared_bytes: linked.shared_bytes,
            instance_bytes: linked.instance_bytes,
            alignment: linked.alignment,
            queue_bytes,
            largest_record: declared.stages.largest,
            diagnosis: 0,
            exchange_stack: linked.exchange_stack,
            operation_stack: linked.operation_stack,
            first_kind: number(kinds.len()),
            kinds: number(family.kinds.len()),
            first_instance: number(instances.len()),
            instances: number(family.instances.len()),
        });
        kinds.extend(family.kinds.iter().map(|kind| KindRecord {
            family: index,
            type_index: kind.0,
            reserved: 0,
        }));
        for instance in &family.instances {
            let variable = sorted.index(&instance.variable).ok_or_else(|| {
                let message = format!("the block {} has no symbol", instance.path);
                NativeError::Image(message)
            })?;
            instances.push(InstanceRecord {
                family: index,
                kind: number(instance.kind),
                path: pool.add(&instance.path),
                type_index: instance.ty.0,
                area: u32::from(instance.area),
                offset: instance.offset,
                variable,
                reserved: 0,
            });
        }
    }
    Ok((records, kinds, instances))
}

fn number(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// The bytes of the staging queue of the family `declared` for a program with `counts` instances of
/// each kind (RU-96): what the renumbering call, a Retire of every instance and a Stop, and an exchange
/// stage at most, and at least the largest record; none for one past 32 bits.
fn queue_bytes(declared: &Family, counts: &[u32]) -> Option<u32> {
    let stages = &declared.stages;
    let each = |staged: &StagedBytes| -> u128 {
        let kinds = staged.kinds.iter().zip(counts);
        kinds
            .map(|(bytes, count)| u128::from(*bytes) * u128::from(*count))
            .sum()
    };
    let instances: u128 = counts.iter().map(|count| u128::from(*count)).sum();
    let bytes = u128::from(stages.exchange.family)
        + each(&stages.exchange)
        + instances * u128::from(stages.retire.family)
        + each(&stages.retire)
        + u128::from(stages.stop.family)
        + each(&stages.stop)
        + u128::from(stages.renumber);
    let largest = u128::from(stages.largest).next_multiple_of(8) + 8;
    u32::try_from(bytes.max(largest)).ok()
}

#[cfg(test)]
#[path = "library_tables_tests.rs"]
mod tests;
