//! Packets from the broker and the queue of complete messages for the scan (specification 32 §8).

use alloc::format;

use super::{Ended, Link, Message, MqttExchange};
use crate::io_drivers::mqtt::codec::{self, ConnectReturnCode, Incoming};
use crate::io_drivers::mqtt::sparkplug;

/// The link as a received packet sees it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    AwaitingConnAck,
    Connected,
    Other,
}

impl MqttExchange {
    /// Takes the bytes `bytes` that came from the broker at `now_ms`. Each whole packet is taken in
    /// order: a CONNACK that accepts starts the session (its subscriptions, Sparkplug's NBIRTH,
    /// then the newest output image that waited), a PUBLISH on a subscribed topic joins the
    /// incoming queue, and a PINGRESP answers the keep alive. A refused CONNACK, a malformed
    /// packet, or a packet the client does not take ends the session, which the next poll closes.
    pub fn received(&mut self, now_ms: u64, bytes: &[u8]) {
        if self.phase() == Phase::Other {
            return;
        }
        let mut buffer = core::mem::take(&mut self.inbound);
        buffer.extend_from_slice(bytes);
        let mut used = 0;
        while self.phase() != Phase::Other {
            match codec::decode(
                buffer.get(used..).unwrap_or_default(),
                self.limits.max_packet_bytes,
            ) {
                Ok(Some((packet, length))) => {
                    used += length;
                    self.take_packet(now_ms, packet);
                }
                Ok(None) => break,
                Err(error) => {
                    let reason = format!("malformed packet from the broker: {error}");
                    let ended = if self.phase() == Phase::AwaitingConnAck {
                        Ended::connect_failed(reason)
                    } else {
                        Ended::disconnected(reason)
                    };
                    self.end_session(now_ms, ended, true);
                }
            }
        }
        if self.phase() == Phase::Other {
            // The session ended with its bytes; the buffer stays for the next one.
            buffer.clear();
        } else {
            buffer.drain(..used);
        }
        self.inbound = buffer;
    }

    /// The link as a received packet sees it.
    fn phase(&self) -> Phase {
        match self.link {
            Link::AwaitingConnAck { .. } => Phase::AwaitingConnAck,
            Link::Connected(_) => Phase::Connected,
            Link::Down { .. } | Link::Opening { .. } | Link::Stopping | Link::Stopped => {
                Phase::Other
            }
        }
    }

    /// Takes one packet from the broker at `now_ms`.
    fn take_packet(&mut self, now_ms: u64, packet: Incoming<'_>) {
        match (self.phase(), packet) {
            (
                Phase::AwaitingConnAck,
                Incoming::ConnAck {
                    return_code: ConnectReturnCode::Accepted,
                    ..
                },
            ) => self.session_up(now_ms),
            (Phase::AwaitingConnAck, Incoming::ConnAck { return_code, .. }) => self.end_session(
                now_ms,
                Ended::connect_failed(format_args!(
                    "the broker refused the connection: {return_code}"
                )),
                true,
            ),
            (Phase::AwaitingConnAck, other) => self.end_session(
                now_ms,
                Ended::connect_failed(format_args!(
                    "the broker sent {} before CONNACK",
                    other.name()
                )),
                true,
            ),
            (
                Phase::Connected,
                Incoming::Publish {
                    topic,
                    payload,
                    packet_id,
                    ..
                },
            ) => {
                if let Some(packet_id) = packet_id {
                    self.queue_bytes(now_ms, &codec::encode_puback(packet_id));
                }
                if self.params.sparkplug.is_none() {
                    self.enqueue(topic, payload);
                } else if self.subscriptions.first().is_some_and(|ncmd| ncmd == topic)
                    && sparkplug::is_rebirth_request(payload)
                {
                    self.rebirth(now_ms);
                }
            }
            (
                Phase::Connected,
                Incoming::SubAck {
                    packet_id,
                    return_codes,
                },
            ) => self.note_suback(packet_id, return_codes),
            (Phase::Connected, Incoming::PingResp) => {
                if let Link::Connected(session) = &mut self.link {
                    session.awaiting_pingresp = false;
                }
            }
            (Phase::Connected, Incoming::ConnAck { .. }) => self.end_session(
                now_ms,
                Ended::disconnected("the broker sent a second CONNACK"),
                true,
            ),
            (Phase::Other, _) => {}
        }
    }

    /// Queues the message of `topic` for the scan when the topic is subscribed; at the queue's
    /// bounds ([`super::MqttLimits`]) the oldest message is dropped and counted.
    fn enqueue(&mut self, topic: &str, payload: &[u8]) {
        let Some(index) = self
            .subscriptions
            .iter()
            .position(|subscribed| subscribed.as_str() == topic)
        else {
            return;
        };
        if payload.len() > self.limits.queue_bytes {
            // A message larger than the whole queue is dropped and counted; the queue stays.
            self.dropped = self.dropped.saturating_add(1);
            return;
        }
        while !self.queue.is_empty()
            && (self.queue.len() >= self.limits.queue_messages
                || self.queued_bytes.saturating_add(payload.len()) > self.limits.queue_bytes)
        {
            if let Some(oldest) = self.queue.pop_front() {
                self.queued_bytes = self.queued_bytes.saturating_sub(oldest.payload.len());
            }
            self.dropped = self.dropped.saturating_add(1);
        }
        self.queued_bytes = self.queued_bytes.saturating_add(payload.len());
        self.queue.push_back(Message {
            topic: index,
            payload: payload.to_vec(),
        });
    }

    /// Notes the topic of a SUBSCRIBE that the broker refused, which a stale read then names.
    fn note_suback(&mut self, packet_id: u16, return_codes: &[u8]) {
        if !return_codes.contains(&0x80) {
            return;
        }
        let topic = usize::from(packet_id)
            .checked_sub(1)
            .and_then(|index| self.subscriptions.get(index))
            .cloned();
        if let (Some(topic), Link::Connected(session)) = (topic, &mut self.link) {
            session.refused = Some(topic);
        }
    }
}
