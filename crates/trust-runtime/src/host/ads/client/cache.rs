use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use trust_ads_core::{PointQuality, PointStatus, QualityState};

use crate::connectors::PointReport;
use crate::runtime::Standstill;
use crate::value::{format_user_value, Value};

use super::{AdsBinding, AdsConnectionState};

#[derive(Clone)]
pub(super) struct AdsSharedCache {
    inner: Arc<Mutex<AdsCacheState>>,
}

#[derive(Debug, Clone)]
struct AdsCacheState {
    state: AdsConnectionState,
    values: BTreeMap<String, Value>,
    qualities: BTreeMap<String, PointQuality>,
    pending_writes: BTreeMap<String, PendingWrite>,
    next_write_generation: u64,
    write_generations: BTreeMap<String, u64>,
    /// The newest value that the runtime gave each point to write.
    given: BTreeMap<String, Value>,
    standstill: Standstill,
}

/// The detail of a point's quality while a write of it waits.
const WRITE_PENDING: &str = "ADS write pending";

#[derive(Debug, Clone)]
pub(super) struct PendingWrite {
    pub(super) value: Value,
    pub(super) generation: u64,
    /// The quality of the point's latest reading, which it has again when the write is dropped.
    reading: PointQuality,
}

#[derive(Debug, Clone)]
pub(super) struct AdsCacheSnapshot {
    pub(super) values: BTreeMap<String, Value>,
    pub(super) qualities: BTreeMap<String, PointQuality>,
    pub(super) pending_writes: BTreeMap<String, Value>,
}

impl AdsSharedCache {
    pub(super) fn new(bindings: &[AdsBinding]) -> Self {
        let qualities = bindings
            .iter()
            .map(|binding| {
                (
                    binding.point.point_name.clone(),
                    PointStatus::cold_start(binding.point.point_name.clone()).quality,
                )
            })
            .collect();
        Self {
            inner: Arc::new(Mutex::new(AdsCacheState {
                state: AdsConnectionState::Disconnected,
                values: BTreeMap::new(),
                qualities,
                pending_writes: BTreeMap::new(),
                next_write_generation: 0,
                write_generations: BTreeMap::new(),
                given: BTreeMap::new(),
                standstill: Standstill::default(),
            })),
        }
    }

    pub(super) fn snapshot(&self) -> AdsCacheSnapshot {
        let guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        AdsCacheSnapshot {
            values: guard.values.clone(),
            qualities: guard.qualities.clone(),
            pending_writes: guard
                .pending_writes
                .iter()
                .map(|(point_name, pending)| (point_name.clone(), pending.value.clone()))
                .collect(),
        }
    }

    pub(super) fn state(&self) -> AdsConnectionState {
        self.inner
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .state
    }

    pub(super) fn set_state(&self, state: AdsConnectionState) {
        self.inner
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .state = state;
    }

    /// Takes what the device gave for the point, `value` with `quality`. While a write of the point
    /// waits, a good reading leaves its quality as pending.
    pub(super) fn take_reading(
        &self,
        point_name: &str,
        value: Option<Value>,
        quality: PointQuality,
    ) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(value) = value.filter(|_| quality.state == QualityState::Good) {
            guard.values.insert(point_name.to_string(), value);
        }
        set_reading_quality(&mut guard, point_name, quality);
    }

    pub(super) fn set_quality(&self, point_name: &str, quality: PointQuality) {
        self.take_reading(point_name, None, quality);
    }

    /// Gives the point the quality `error` for `sample`, which its global did not take. A value that
    /// the device gave meanwhile keeps its own quality: a point that only reports changes might never
    /// give it again.
    pub(super) fn refuse_sample(
        &self,
        point_name: &str,
        sample: Option<&Value>,
        error: &PointQuality,
    ) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if guard.values.get(point_name) == sample {
            set_reading_quality(&mut guard, point_name, error.clone());
        }
    }

    pub(super) fn revoke_good_authority(&self, point_names: &[&str], detail: &str) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        for point_name in point_names {
            if let Some(pending) = guard.pending_writes.get_mut(*point_name)
                && pending.reading.state == QualityState::Good
            {
                pending.reading.mark_stale(detail);
            }
            let Some(quality) = guard.qualities.get_mut(*point_name) else {
                continue;
            };
            if quality.state == QualityState::Good {
                quality.mark_stale(detail);
            }
        }
    }

    pub(super) fn queue_write(&self, point_name: String, value: Value) -> u64 {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        guard.given.insert(point_name.clone(), value.clone());
        queue(&mut guard, point_name, value)
    }

    /// The program stopped or faulted.
    pub(super) fn program_stopped(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        guard.standstill.begins();
    }

    /// A scan gave the values of every point.
    pub(super) fn program_scanned(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        guard.standstill.ends();
    }

    /// The device is connected anew and may have been started again: each of `points` is written once more
    /// with the newest value that it was given (specification 11, "Points that are read and written").
    pub(super) fn connected<'p>(&self, points: impl Iterator<Item = &'p str>) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        guard.standstill.connected();
        for point in points {
            if guard.pending_writes.contains_key(point) {
                continue;
            }
            if let Some(value) = guard.given.get(point).cloned() {
                queue(&mut guard, point.to_string(), value);
            }
        }
    }

    /// Drops the point's write that waits, or whose answer is outstanding: its value is the device's
    /// again.
    pub(super) fn drop_write(&self, point_name: &str) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        guard.given.remove(point_name);
        guard.write_generations.remove(point_name);
        let Some(dropped) = guard.pending_writes.remove(point_name) else {
            return;
        };
        if let Some(quality) = guard.qualities.get_mut(point_name)
            && quality.detail.as_deref() == Some(WRITE_PENDING)
        {
            *quality = dropped.reading;
        }
    }

    /// The writes that go out now, and each point's newest.
    pub(super) fn pending_write_batch(
        &self,
    ) -> (BTreeMap<String, PendingWrite>, BTreeMap<String, u64>) {
        let guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if guard.standstill.keeps_back() {
            return (BTreeMap::new(), BTreeMap::new());
        }
        (
            guard.pending_writes.clone(),
            guard.write_generations.clone(),
        )
    }

    pub(super) fn reject_write(&self, point_name: &str, now_ms: u64, detail: String) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        next_generation(&mut guard, point_name);
        guard.pending_writes.remove(point_name);
        guard.given.remove(point_name);
        guard
            .qualities
            .insert(point_name.to_string(), PointQuality::error(now_ms, detail));
    }

    /// The device took the write `generation` of the point: its value is the point's until the device
    /// gives another (specification 11, "Points that are read and written" item 3). Whether the write
    /// was still the point's latest.
    pub(super) fn ack_write_if_current(
        &self,
        point_name: &str,
        generation: u64,
        now_ms: u64,
    ) -> bool {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if !pending_generation_matches(&guard, point_name, generation) {
            return false;
        }
        if let Some(written) = guard.pending_writes.remove(point_name) {
            guard.values.insert(point_name.to_string(), written.value);
        }
        guard
            .qualities
            .insert(point_name.to_string(), PointQuality::good(now_ms));
        true
    }

    pub(super) fn fail_write_if_current(
        &self,
        point_name: &str,
        generation: u64,
        quality: PointQuality,
    ) -> bool {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if !pending_generation_matches(&guard, point_name, generation) {
            return false;
        }
        guard.pending_writes.remove(point_name);
        guard.qualities.insert(point_name.to_string(), quality);
        true
    }

    pub(super) fn mark_reconnecting(&self, now_ms: u64, reconnect_backoff_ms: u64, detail: String) {
        self.project_reconnecting(now_ms, reconnect_backoff_ms, detail, None);
    }

    pub(super) fn mark_reconnecting_preserving(
        &self,
        now_ms: u64,
        reconnect_backoff_ms: u64,
        detail: String,
        write_generation_baseline: &BTreeMap<String, u64>,
    ) {
        self.project_reconnecting(
            now_ms,
            reconnect_backoff_ms,
            detail,
            Some(write_generation_baseline),
        );
    }

    fn project_reconnecting(
        &self,
        now_ms: u64,
        reconnect_backoff_ms: u64,
        detail: String,
        write_generation_baseline: Option<&BTreeMap<String, u64>>,
    ) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        guard.state = AdsConnectionState::Reconnecting;
        let detail = format!(
            "{detail}; retry after {} ms",
            now_ms.saturating_add(reconnect_backoff_ms)
        );
        let protected = write_generation_baseline
            .map(|baseline| changed_write_points(&guard, baseline))
            .unwrap_or_default();
        for pending in guard.pending_writes.values_mut() {
            pending.reading.mark_stale(detail.clone());
        }
        for (point_name, quality) in &mut guard.qualities {
            if quality.state != QualityState::Good && protected.contains(point_name) {
                continue;
            }
            quality.mark_stale(detail.clone());
        }
    }

    pub(super) fn mark_faulted(&self, now_ms: u64, detail: String) {
        self.project_faulted(now_ms, detail, None);
    }

    pub(super) fn mark_faulted_preserving(
        &self,
        now_ms: u64,
        detail: String,
        write_generation_baseline: &BTreeMap<String, u64>,
    ) {
        self.project_faulted(now_ms, detail, Some(write_generation_baseline));
    }

    fn project_faulted(
        &self,
        now_ms: u64,
        detail: String,
        write_generation_baseline: Option<&BTreeMap<String, u64>>,
    ) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        guard.state = AdsConnectionState::Faulted;
        let protected = write_generation_baseline
            .map(|baseline| changed_write_points(&guard, baseline))
            .unwrap_or_default();
        for pending in guard.pending_writes.values_mut() {
            pending.reading.mark_error(now_ms, detail.clone());
        }
        for (point_name, quality) in &mut guard.qualities {
            if quality.state != QualityState::Good && protected.contains(point_name) {
                continue;
            }
            quality.mark_error(now_ms, detail.clone());
        }
    }

    pub(super) fn statuses(&self) -> Vec<PointStatus> {
        self.inner
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .qualities
            .iter()
            .map(|(point_name, quality)| PointStatus {
                point_name: point_name.clone(),
                quality: quality.clone(),
            })
            .collect()
    }

    /// The points `names`, each with its latest value.
    pub(super) fn reports<'a>(&self, names: impl Iterator<Item = &'a str>) -> Vec<PointReport> {
        let guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        names
            .map(|name| {
                let quality = guard.qualities.get(name);
                PointReport {
                    name: name.to_owned(),
                    value: guard.values.get(name).map(format_user_value),
                    problem: quality
                        .filter(|quality| quality.state != QualityState::Good)
                        .and_then(|quality| quality.detail.clone()),
                }
            })
            .collect()
    }

    pub(super) fn status(&self, point_name: &str) -> Option<PointStatus> {
        self.inner
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .qualities
            .get(point_name)
            .cloned()
            .map(|quality| PointStatus {
                point_name: point_name.to_string(),
                quality,
            })
    }
}

/// A replacement write inherits the last reading's quality, even when the reading failed.
fn set_reading_quality(state: &mut AdsCacheState, point_name: &str, mut quality: PointQuality) {
    if let Some(pending) = state.pending_writes.get_mut(point_name) {
        pending.reading = quality.clone();
        if quality.state == QualityState::Good {
            quality = PointQuality::stale(WRITE_PENDING);
        }
    }
    state.qualities.insert(point_name.to_string(), quality);
}

/// Lets `value` wait to be written to the point, in place of one that waits. The write's generation.
fn queue(state: &mut AdsCacheState, point_name: String, value: Value) -> u64 {
    let generation = next_generation(state, point_name.as_str());
    let shown = state
        .qualities
        .insert(point_name.clone(), PointQuality::stale(WRITE_PENDING));
    let reading = match state.pending_writes.remove(point_name.as_str()) {
        Some(replaced) => replaced.reading,
        None => shown.unwrap_or_else(|| PointQuality::stale(WRITE_PENDING)),
    };
    state.pending_writes.insert(
        point_name,
        PendingWrite {
            value,
            generation,
            reading,
        },
    );
    generation
}

fn next_generation(state: &mut AdsCacheState, point_name: &str) -> u64 {
    // Dropping a command removes its generation from the point without ever reusing it for the next one.
    state.next_write_generation = state.next_write_generation.wrapping_add(1);
    let generation = state.next_write_generation;
    state
        .write_generations
        .insert(point_name.to_string(), generation);
    generation
}

fn pending_generation_matches(state: &AdsCacheState, point_name: &str, generation: u64) -> bool {
    state
        .pending_writes
        .get(point_name)
        .is_some_and(|pending| pending.generation == generation)
}

fn changed_write_points(
    state: &AdsCacheState,
    write_generation_baseline: &BTreeMap<String, u64>,
) -> BTreeSet<String> {
    state
        .write_generations
        .iter()
        .filter(|&(point_name, current)| {
            write_generation_baseline.get(point_name.as_str()).copied() != Some(*current)
        })
        .map(|(point_name, _)| point_name.clone())
        .collect()
}
