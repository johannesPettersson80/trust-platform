//! The points of a changed program (specification 32 §5): an online change gives a running exchange the
//! places, types and accepted values that its tag mappings have in the new program.

use alloc::vec::Vec;

use super::{MqttExchange, Snapshot};
use crate::io_drivers::mqtt::payload::{self, ImageValue};
use crate::io_drivers::mqtt::points::{InputPoint, OutputPoint};
use crate::status::IoDriverHealth;

impl MqttExchange {
    /// Takes `inputs` and `outputs` in place of the driver's typed points, whose topics they have in
    /// the same order. The session and its subscriptions stay, and messages not yet read convert to
    /// the new points. An input keeps its last accepted value while its type stays and it accepts the
    /// value, and the reason of a message that did not convert while its point stays. An output image
    /// that waits is dropped, since the next one has the new layout. New types of the metrics of
    /// Sparkplug B are announced by a rebirth, which the next handoff brings with its values.
    ///
    /// It gives the inputs, by their numbers, whose last accepted value counts no more.
    pub fn change_points(
        &mut self,
        inputs: Vec<InputPoint>,
        outputs: Vec<OutputPoint>,
    ) -> Vec<usize> {
        let before = &self.params.input_points;
        let mut dropped = Vec::new();
        if let Snapshot::Points(values) = &mut self.snapshot {
            let points = before.iter().zip(&inputs);
            for (index, (value, (old, new))) in values.iter_mut().zip(points).enumerate() {
                let counts = |held: &ImageValue| {
                    old.data_type == new.data_type && payload::check_accepted(new, *held).is_ok()
                };
                if value.as_ref().is_some_and(|held| !counts(held)) {
                    *value = None;
                    dropped.push(index);
                }
            }
        }
        if let Some((index, reason)) = self.input_failure.take() {
            // Only a later message can convert, even if the new range would take the old value.
            let kept = before
                .get(index)
                .and_then(|old| inputs.iter().position(|new| new.topic == old.topic));
            if let Some(index) = kept {
                self.input_failure = Some((index, reason));
            } else if self.paths.input == self.policy_health(&reason) {
                self.paths.input = IoDriverHealth::Ok;
            }
        }
        let types = |points: &[OutputPoint]| -> Vec<_> {
            points.iter().map(|point| point.data_type).collect()
        };
        let retyped = types(&self.params.output_points) != types(&outputs);
        if self.params.output_points != outputs {
            self.pending = None;
            self.last_image = None;
        }
        self.params.input_points = inputs;
        self.params.output_points = outputs;
        // A session that is not up yet begins with its birth.
        self.birth_due |= retyped && self.params.sparkplug.is_some() && self.is_connected();
        dropped
    }
}
