//! Tutorial 24 (alarms in the runtime display, on examples/hmi_tank_level) as its README walks
//! it: the operator logs in, raises the setpoint and handles the high-level alarm, shelves and
//! unshelves it, trips the inlet pump with the valve fully open in Manual, follows the first out
//! while the tank drains to the low alarm, resets the trip and acknowledges what cleared; and the
//! README's changes to try. Each action goes through the requests the runtime display sends
//! (specification 39 §12, specification 40 §4 and §5), and each value and time is read with
//! `ctl read`, in the runtime's logical time. The README works the times out from the tank's mass
//! balance A · dh/dt = q_in − c · √h, with A = 0.2 m² and c = 0.02 m^(5/2)/s (`simulation.toml`).

use std::cell::Cell;

use serde_json::{json, Value};

use super::*;

/// The longest wait of a step: the level takes about 38 s from 1.5 m to the high limit.
const RISE: Duration = Duration::from_secs(120);

/// A JSON request to the runtime display: the status, the JSON answer and any cookie it sets.
fn http(
    method: &str,
    url: &str,
    cookie: Option<&str>,
    body: Option<&Value>,
) -> (u16, Value, String) {
    let response = if method == "POST" {
        let mut request = ureq::post(url)
            .config()
            .http_status_as_error(false)
            .build()
            .header("Content-Type", "application/json");
        if let Some(cookie) = cookie {
            request = request.header("Cookie", cookie);
        }
        request.send(body.map_or_else(String::new, Value::to_string))
    } else {
        let mut request = ureq::get(url).config().http_status_as_error(false).build();
        if let Some(cookie) = cookie {
            request = request.header("Cookie", cookie);
        }
        request.call()
    };
    let mut response = response.unwrap_or_else(|error| panic!("{method} {url}: {error}"));
    let status = response.status().as_u16();
    let cookie = response
        .headers()
        .get("Set-Cookie")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let text = response.body_mut().read_to_string().unwrap_or_default();
    (
        status,
        serde_json::from_str(&text).unwrap_or(Value::Null),
        cookie,
    )
}

/// A session on the runtime display, on its Overview page.
struct Display {
    base: String,
    cookie: String,
    bundle: Value,
    /// The user, whose name starts each command id: the runtime remembers an id for ten minutes,
    /// whichever session sent it, and answers a repeated one with its first answer without a
    /// second write (specification 39, §12.8 item 5).
    user: String,
    sent: Cell<u64>,
}

impl Display {
    /// Logs in as `user`, whose demo password equals the name, with the role of the same name.
    fn log_in(runtime: &Runtime, user: &str) -> Self {
        let base = runtime.web_base();
        let (status, answer, cookie) = http(
            "POST",
            &format!("{base}/api/hmi/login"),
            None,
            Some(&json!({"user": user, "password": user})),
        );
        assert_eq!(
            (status, &answer["role"]),
            (200, &json!(user)),
            "the login of {user}: {answer}"
        );
        let cookie = cookie.split(';').next().unwrap_or_default().to_string();
        let (status, page, _) = http(
            "GET",
            &format!("{base}/api/hmi/page?name=overview"),
            Some(&cookie),
            None,
        );
        assert_eq!(status, 200, "the Overview: {page}");
        Self {
            base,
            cookie,
            bundle: page["bundle"].clone(),
            user: user.to_string(),
            sent: Cell::new(0),
        }
    }

    fn post(&self, path: &str, mut body: Value) {
        self.sent.set(self.sent.get() + 1);
        body["id"] = json!(format!("tutorial-{}-{}", self.user, self.sent.get()));
        let (status, answer, _) = http(
            "POST",
            &format!("{}{path}", self.base),
            Some(&self.cookie),
            Some(&body),
        );
        assert_eq!(
            (status, &answer["outcome"]),
            (200, &json!("applied")),
            "{body}: {answer}"
        );
    }

    /// What a control of the Overview sends: `write` with the value entered, or a pulse.
    fn command(&self, object: &str, action: &str, value: Option<Value>) {
        let mut body = json!({
            "bundle": self.bundle, "page": "overview", "object": object, "action": action,
        });
        if let Some(value) = value {
            body["value"] = value;
        }
        self.post("/api/hmi/command", body);
    }

    /// What a button of an alarm's row or details sends: Acknowledge, a shelving, Unshelve, a
    /// comment, Take out of service, Return to service.
    fn act(&self, alarm: &str, action: &str, value: Option<Value>) {
        let mut body = json!({"alarm": alarm, "action": action});
        if let Some(value) = value {
            body["value"] = value;
        }
        self.post("/api/hmi/alarm", body);
    }

    /// The alarm lists and the event log, as the display reads them for this session.
    fn alarms(&self) -> Value {
        let (status, body, _) = http(
            "GET",
            &format!("{}/api/hmi/alarms", self.base),
            Some(&self.cookie),
            None,
        );
        assert_eq!(status, 200, "{body}");
        body
    }

    /// The alarms once `holds` holds for them.
    fn alarms_when(&self, runtime: &Runtime, what: &str, holds: impl Fn(&Value) -> bool) -> Value {
        let mut found = Value::Null;
        runtime.wait_until(STEP, what, || {
            found = self.alarms();
            holds(&found)
        });
        found
    }
}

/// The entry of `path` in the list `list` (`active`, `shelved`, `suppressed`, `out_of_service`)
/// of the display's alarms.
fn entry<'a>(alarms: &'a Value, list: &str, path: &str) -> Option<&'a Value> {
    alarms["alarms"][list]
        .as_array()?
        .iter()
        .find(|alarm| alarm["path"] == path)
}

/// The paths listed in `list`.
fn listed(alarms: &Value, list: &str) -> Vec<String> {
    alarms["alarms"][list]
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .filter_map(|alarm| alarm["path"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Whether the entry offers the session `action`.
fn offers(alarm: &Value, action: &str) -> bool {
    alarm["actions"]
        .as_array()
        .is_some_and(|actions| actions.iter().any(|offered| offered == action))
}

/// The events of the log of kind `kind` about the alarm at `path`.
fn events<'a>(alarms: &'a Value, kind: &str, path: &str) -> Vec<&'a Value> {
    alarms["events"]
        .as_array()
        .map(|events| {
            events
                .iter()
                .filter(|event| event["kind"] == kind && event["path"] == path)
                .collect()
        })
        .unwrap_or_default()
}

/// One `ctl read` of `paths`: the logical time of its scan in seconds and each value as printed,
/// or `None` while the read fails.
fn read_scan(runtime: &Runtime, paths: &[&str]) -> Option<(f64, Vec<String>)> {
    let mut args = vec!["read"];
    args.extend_from_slice(paths);
    let output = runtime.ctl(&args);
    if !output.status.success() {
        return None;
    }
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    let nanoseconds: f64 = printed
        .split_whitespace()
        .find_map(|word| word.strip_prefix("time_ns="))
        .and_then(|time| time.parse().ok())
        .unwrap_or_else(|| panic!("`ctl read` printed no time: {printed}"));
    let values = paths
        .iter()
        .map(|path| {
            printed
                .lines()
                .find_map(|line| {
                    line.strip_prefix(&format!("{path} : "))
                        .and_then(|rest| rest.split_once(" = "))
                        .map(|(_, value)| value.to_string())
                })
                .unwrap_or_else(|| panic!("`ctl read` printed no value of {path}: {printed}"))
        })
        .collect();
    Some((nanoseconds / 1e9, values))
}

/// Reads `paths` until one scan's values satisfy `accept`; returns that scan's time and values.
/// `before` sees the time and the values of each scan read before it.
fn first_scan(
    runtime: &Runtime,
    timeout: Duration,
    what: &str,
    paths: &[&str],
    accept: impl Fn(&[String]) -> bool,
    mut before: impl FnMut(f64, &[String]),
) -> (f64, Vec<String>) {
    let mut found = None;
    runtime.wait_until(timeout, what, || match read_scan(runtime, paths) {
        Some((time, values)) if accept(&values) => {
            found = Some((time, values));
            true
        }
        Some((time, values)) => {
            before(time, &values);
            false
        }
        None => false,
    });
    found.expect("the accepted scan")
}

/// An `LREAL` as `ctl read` prints it.
fn number(printed: &str) -> f64 {
    printed
        .parse()
        .unwrap_or_else(|_| panic!("a number: {printed}"))
}

#[test]
fn tutorial_24_handles_the_tank_alarms_as_its_readme_walks_them() {
    // examples/tutorials/24_hmi_alarms/README.md, steps 3 to 14 and its first two Try-its, with
    // the values of its run:
    // - step 3: the level near 1.51 m in Auto, FV-101 near 49 %, the pump running, no active
    //   alarm, and the rise alarm listed as suppressed;
    // - step 5: the setpoint 2.6 m brings T-101 level high as the level passes 2.5 m, 37.5 s later
    //   in the run; no scan below the limit shows it; it is listed Medium and unacknowledged, its
    //   reading the level just above 2.500;
    // - step 6: Raised 1 and not the first out; Acknowledge keeps it active and listed;
    // - steps 7 and 8: shelved for 15 min it leaves the active list for the shelved one, and
    //   Unshelve brings it back unacknowledged, since the level is still high;
    // - Try-it: an engineer takes it out of service and returns it, unacknowledged; an operator
    //   is offered neither;
    // - step 9: Manual at 100 % brings the rise alarm, which is no longer suppressed, and just
    //   above 2.8 m, 3.6 s later in the run, the high-high alarm comes in and trips the pump: the
    //   inflow stops and the level falls;
    // - step 10: the high-high alarm is High, latching, the first out, and offers Reset;
    // - step 11: back in Auto the rise alarm is suppressed again; the tank drains, the high alarm
    //   is cleared but listed, and below 0.3 m, 22.5 s after the trip by (2A/c)(√2.8 − √0.3), the
    //   low alarm comes in while the latched high-high alarm stays active and the first out;
    // - step 12: Reset trip, pressed at 0.10 m as in the run, resets the latch and the group and
    //   the pump runs; the level falls for about 2.7 s more, to about 0.07 m, and the low alarm
    //   clears above 0.35 m about 17 s after the reset; three cleared alarms stay listed,
    //   unacknowledged;
    // - step 13: acknowledged, the list is empty;
    // - step 14 and Try-it: the event log holds the transitions and the actions with their users,
    //   and a comment on the suppressed alarm.
    // Catches a README whose times or limits the example does not produce, an alarm that does
    // not latch, a first out that moves to a later alarm, a rise alarm shown in Auto, a shelved
    // or returned alarm that comes back acknowledged, an operator offered an engineer's action,
    // and cleared alarms that leave the list unacknowledged.
    let runtime = ExampleRuntime::new("hmi_tank_level").web().start();
    let operator = Display::log_in(&runtime, "operator");

    let start = operator.alarms_when(&runtime, "step 3: the first alarm read", |alarms| {
        !listed(alarms, "suppressed").is_empty()
    });
    assert_eq!(
        (listed(&start, "active"), listed(&start, "suppressed")),
        (Vec::<String>::new(), vec!["Tank.Vessel.Rising".to_string()]),
        "step 3: no alarms, one suppressed"
    );
    let (_, values) = read_scan(
        &runtime,
        &[
            "Tank.Level",
            "Tank.Setpoint",
            "Tank.ValveOpening",
            "Tank.Pump.Running",
        ],
    )
    .expect("step 3: the start values");
    assert!(
        (1.49..1.53).contains(&number(&values[0]))
            && values[1] == "1.5"
            && (47.0..51.0).contains(&number(&values[2]))
            && values[3] == "true",
        "step 3: the level near 1.51 m, FV-101 near 49 %, the pump running: {values:?}"
    );

    operator.command("setpoint-1", "write", Some(json!(2.6)));
    let (written, _) = first_scan(
        &runtime,
        STEP,
        "step 5: the setpoint applied",
        &["Tank.Setpoint"],
        |values| values[0] == "2.6",
        |_, _| {},
    );
    let (high, values) = first_scan(
        &runtime,
        RISE,
        "step 5: T-101 level high",
        &["Tank.Vessel.High.Active", "Tank.Level"],
        |values| values[0] == "true",
        |_, values| {
            assert!(
                number(&values[1]) <= 2.5,
                "step 5: no high alarm above the limit: {values:?}"
            );
        },
    );
    // `ctl read` polls, so the scan it reads can come a few scans after the alarm's: the level at
    // the alarm is the alarm's own record, checked below. From the alarm on, the level rises
    // toward the setpoint 2.6 m, so every scan shows it above the limit.
    let level = number(&values[1]);
    assert!(
        level > 2.5,
        "step 5: the alarm is active with the level above 2.5 m: {level}"
    );
    assert!(
        (36.0..=39.5).contains(&(high - written)),
        "step 5: 37.5 s after the setpoint in the README's run: {}",
        high - written
    );
    let alarms = operator.alarms_when(&runtime, "step 5: the alarm listed", |alarms| {
        entry(alarms, "active", "Tank.Vessel.High").is_some()
    });
    let listed_high = entry(&alarms, "active", "Tank.Vessel.High").expect("listed");
    assert_eq!(
        (
            &listed_high["message"],
            &listed_high["priority"],
            &listed_high["equipment"],
            &listed_high["unacknowledged"],
            &listed_high["raise_count"],
            &listed_high["first_out"],
        ),
        (
            &json!("T-101 level high"),
            &json!("medium"),
            &json!("Tank.Vessel"),
            &json!(true),
            &json!(1),
            &json!(false),
        ),
        "steps 5 and 6: {listed_high}"
    );
    let raised = &listed_high["raised"];
    assert!(
        raised["limit"] == json!(2.5)
            && raised["high"] == json!(true)
            && raised["value"]
                .as_f64()
                .is_some_and(|value| value > 2.5 && value < 2.51),
        "step 5: the level against its limit when the alarm came in, 2.5002 > 2.5000: {raised}"
    );

    operator.act("Tank.Vessel.High", "acknowledge", None);
    operator.alarms_when(&runtime, "step 6: acknowledged, still listed", |alarms| {
        entry(alarms, "active", "Tank.Vessel.High")
            .is_some_and(|alarm| alarm["unacknowledged"] == false && alarm["active"] == true)
    });

    operator.act("Tank.Vessel.High", "shelve", Some(json!(900)));
    operator.alarms_when(&runtime, "step 7: shelved", |alarms| {
        entry(alarms, "active", "Tank.Vessel.High").is_none()
            && entry(alarms, "shelved", "Tank.Vessel.High").is_some()
    });
    operator.act("Tank.Vessel.High", "unshelve", None);
    let alarms = operator.alarms_when(&runtime, "step 8: back, unacknowledged", |alarms| {
        entry(alarms, "active", "Tank.Vessel.High")
            .is_some_and(|alarm| alarm["unacknowledged"] == true)
            && listed(alarms, "shelved").is_empty()
    });
    let back = entry(&alarms, "active", "Tank.Vessel.High").expect("listed");
    assert!(
        !offers(back, "remove-from-service"),
        "Try it: an operator cannot take an alarm out of service: {back}"
    );

    let engineer = Display::log_in(&runtime, "engineer");
    let alarms = engineer.alarms();
    let offered = entry(&alarms, "active", "Tank.Vessel.High").expect("listed");
    assert!(
        offers(offered, "remove-from-service"),
        "Try it: an engineer can: {offered}"
    );
    engineer.act("Tank.Vessel.High", "remove-from-service", None);
    let alarms = operator.alarms_when(&runtime, "Try it: out of service", |alarms| {
        entry(alarms, "active", "Tank.Vessel.High").is_none()
            && entry(alarms, "out_of_service", "Tank.Vessel.High").is_some()
    });
    let out = entry(&alarms, "out_of_service", "Tank.Vessel.High").expect("listed");
    assert!(
        !offers(out, "return-to-service"),
        "Try it: an operator cannot return it: {out}"
    );
    engineer.act("Tank.Vessel.High", "return-to-service", None);
    operator.alarms_when(&runtime, "Try it: back, unacknowledged", |alarms| {
        entry(alarms, "active", "Tank.Vessel.High")
            .is_some_and(|alarm| alarm["unacknowledged"] == true && alarm["active"] == true)
            && listed(alarms, "out_of_service").is_empty()
    });

    operator.command("mode-selector-1", "write", Some(json!("Manual")));
    operator.command("numeric-input-1", "write", Some(json!(100)));
    let (opened, _) = first_scan(
        &runtime,
        STEP,
        "step 9: the valve opening applied",
        &["Tank.ManualOpening"],
        |values| values[0] == "100.0",
        |_, _| {},
    );
    let (trip, values) = first_scan(
        &runtime,
        STEP,
        "step 9: the high-high trip",
        &[
            "Tank.Vessel.HighHigh.Active",
            "Tank.Level",
            "Tank.Pump.Tripped",
            "Tank.Inflow",
            "Tank.Vessel.Rising.Active",
        ],
        |values| values[0] == "true",
        |_, values| {
            assert!(
                number(&values[1]) <= 2.8,
                "step 9: no high-high alarm above 2.8 m: {values:?}"
            );
        },
    );
    // `ctl read` polls, so the scan it reads can come a few scans after the trip, when the level
    // already falls inside the alarm's deadband: the level at the trip is the alarm's own record,
    // checked below. From the trip on, every scan shows the pump tripped and no inflow.
    assert!(
        number(&values[1]) < 2.82 && values[2..4] == ["true", "0.0"],
        "step 9: the trip stops the inflow: {values:?}"
    );
    assert!(
        (2.5..=5.0).contains(&(trip - opened)),
        "step 9: 3.6 s after the valve opening in the README's run: {}",
        trip - opened
    );
    let alarms = operator.alarms_when(&runtime, "step 9: the trip listed", |alarms| {
        entry(alarms, "active", "Tank.Vessel.HighHigh").is_some()
    });
    assert!(
        entry(&alarms, "active", "Tank.Vessel.Rising").is_some(),
        "step 9: the rise alarm came in before the trip, its suppression ended in Manual: {alarms}"
    );
    let tripped = entry(&alarms, "active", "Tank.Vessel.HighHigh").expect("listed");
    assert_eq!(
        (
            &tripped["priority"],
            &tripped["latching"],
            &tripped["first_out"],
            offers(tripped, "reset"),
        ),
        (&json!("high"), &json!(true), &json!(true), true),
        "step 10: the high-high alarm, the first out: {tripped}"
    );
    let raised = &tripped["raised"];
    assert!(
        raised["limit"] == json!(2.8)
            && raised["high"] == json!(true)
            && raised["value"]
                .as_f64()
                .is_some_and(|value| value > 2.8 && value < 2.82),
        "step 9: the level against its limit when the trip came in, just above 2.8 m: {raised}"
    );

    operator.command("mode-selector-1", "write", Some(json!("Auto")));
    operator.command("setpoint-1", "write", Some(json!(1.5)));
    operator.alarms_when(
        &runtime,
        "step 11: the rise alarm suppressed in Auto",
        |alarms| {
            entry(alarms, "active", "Tank.Vessel.Rising").is_none()
                && entry(alarms, "suppressed", "Tank.Vessel.Rising").is_some()
        },
    );
    let (low, values) = first_scan(
        &runtime,
        Duration::from_secs(60),
        "step 11: T-101 level low",
        &[
            "Tank.Vessel.Low.Active",
            "Tank.Level",
            "Tank.Vessel.HighHigh.Active",
            "Tank.Pump.Tripped",
        ],
        |values| values[0] == "true",
        |_, values| {
            assert!(
                number(&values[1]) >= 0.3,
                "step 11: no low alarm above 0.3 m: {values:?}"
            );
        },
    );
    // As at step 5, the level at the alarm is its own record, checked below: the tank drains at
    // 0.1·√0.3 ≈ 0.055 m/s there, 0.01 m in 0.18 s, and main's CI on macOS read 0.285 m, about
    // 0.28 s after the level passed 0.3 m (3 December 2026). Until the reset the level falls, so
    // every scan from the alarm on shows it below the limit, the high-high alarm latched and the
    // pump tripped.
    let level = number(&values[1]);
    assert!(
        level < 0.3 && values[2..] == ["true", "true"],
        "step 11: the low alarm below 0.3 m, the high-high alarm latched, the pump tripped: \
         {values:?}"
    );
    assert!(
        (21.5..=23.5).contains(&(low - trip)),
        "step 11: the tank drains from 2.8 m to 0.3 m in (2A/c)(√2.8 − √0.3) = 22.5 s: {}",
        low - trip
    );
    let alarms = operator.alarms_when(&runtime, "step 11: the low alarm listed", |alarms| {
        entry(alarms, "active", "Tank.Vessel.Low").is_some()
    });
    assert_eq!(
        (
            &entry(&alarms, "active", "Tank.Vessel.HighHigh").expect("listed")["first_out"],
            &entry(&alarms, "active", "Tank.Vessel.Low").expect("listed")["first_out"],
            &entry(&alarms, "active", "Tank.Vessel.High").expect("listed")["active"],
        ),
        (&json!(true), &json!(false), &json!(false)),
        "step 11: the high-high alarm stays the first out; the high alarm cleared, still listed"
    );
    // The scan that raised the low alarm is the first below 0.3 m. The tank falls 0.0055 m in
    // one 100 ms cycle there, so its level lies within 0.01 m of the limit.
    let raised = &entry(&alarms, "active", "Tank.Vessel.Low").expect("listed")["raised"];
    assert!(
        raised["limit"] == json!(0.3)
            && raised["high"] == json!(false)
            && raised["value"]
                .as_f64()
                .is_some_and(|value| value < 0.3 && value > 0.29),
        "step 11: the level against its limit when the low alarm came in, just below 0.3 m: \
         {raised}"
    );

    // The README's run pressed Reset trip at 0.10 m, and how far the level falls after the reset
    // depends on the level then, so the walk presses it there too.
    first_scan(
        &runtime,
        STEP,
        "step 12: the level down to 0.10 m, where the README's run pressed Reset trip",
        &["Tank.Level"],
        |values| number(&values[0]) <= 0.10,
        |_, _| {},
    );
    operator.command("pulse-button-1", "pulse", None);
    let (running, values) = first_scan(
        &runtime,
        STEP,
        "step 12: the pump runs again",
        &[
            "Tank.Pump.Running",
            "Tank.Vessel.HighHigh.Active",
            "Tank.Level",
        ],
        |values| values[..2] == ["true", "false"],
        |_, _| {},
    );
    // The controller tracked 0 % while the pump was tripped, so it opens the valve from closed,
    // about 4 % a second, and the level falls until the inflow meets the outflow. At 0.1 m the
    // tank drains at 0.1·√0.1 ≈ 0.03 m/s (c/A = 0.1), and the inflow grows by 0.05 m³/s × 4 % /
    // 0.2 m² = 0.01 m/s each second: they meet after about 2.7 s, and the level falls by about
    // half of 2.7 s × 0.03 m/s ≈ 0.04 m, to about 0.07 m. The lower the level at the reset, the
    // less flows out, so the sooner the inflow meets it and the less the level falls: a reset
    // read at 0.06 m bottoms out near 0.04 m after about 2 s. The first read after the reset
    // comes some hundred milliseconds after the read at 0.10 m (0.084 m in a run on the builder),
    // so the bounds hold for a reset read down to 0.06 m.
    let at_reset = number(&values[2]);
    let mut lowest = (running, at_reset);
    let (cleared, values) = first_scan(
        &runtime,
        Duration::from_secs(90),
        "step 12: the low alarm returns to normal",
        &["Tank.Vessel.Low.Active", "Tank.Level"],
        |values| values[0] == "false",
        |time, values| {
            let level = number(&values[1]);
            if level < lowest.1 {
                lowest = (time, level);
            }
            assert!(
                level <= 0.35,
                "step 12: the low alarm still active above 0.35 m, the limit and its deadband: \
                 {values:?}"
            );
        },
    );
    assert!(
        at_reset > 0.06
            && (1.5..=3.5).contains(&(lowest.0 - running))
            && lowest.1 > 0.035
            && lowest.1 < 0.075,
        "step 12: reset at 0.10 m, the level falls for 2.7 s more, to 0.07 m, as in the README's \
         run: {} s, from {at_reset} m to {} m",
        lowest.0 - running,
        lowest.1
    );
    // The alarm keeps no reading of its clearing, and the scan read can come a few scans after
    // it while the level rises: every scan read while the alarm was active showed the level at
    // most 0.35 m, above, and every scan from the clearing on shows it above.
    let level = number(&values[1]);
    assert!(
        level > 0.35 && (15.0..=20.0).contains(&(cleared - running)),
        "step 12: the low alarm returns to normal above 0.35 m, the limit and its deadband, 17.2 s \
         after the reset in the README's run: {level} m, {} s",
        cleared - running
    );
    let alarms = operator.alarms_when(&runtime, "step 12: three cleared alarms", |alarms| {
        listed(alarms, "active").len() == 3
            && alarms["alarms"]["active"]
                .as_array()
                .is_some_and(|entries| entries.iter().all(|alarm| alarm["active"] == false))
    });
    let mut paths = listed(&alarms, "active");
    paths.sort();
    assert_eq!(
        paths,
        [
            "Tank.Vessel.High",
            "Tank.Vessel.HighHigh",
            "Tank.Vessel.Low"
        ],
        "step 12: cleared, still listed"
    );
    assert!(
        alarms["alarms"]["active"]
            .as_array()
            .is_some_and(|entries| entries
                .iter()
                .all(|alarm| alarm["unacknowledged"] == true && alarm["first_out"] == false)),
        "step 12: unacknowledged, and no first out after the reset: {alarms}"
    );

    for path in &paths {
        operator.act(path, "acknowledge", None);
    }
    operator.alarms_when(&runtime, "step 13: no alarms", |alarms| {
        listed(alarms, "active").is_empty()
    });

    operator.act(
        "Tank.Vessel.Rising",
        "comment",
        Some(json!("Rises fast after each setpoint step")),
    );
    let log = operator.alarms_when(&runtime, "Try it: the comment logged", |alarms| {
        !events(alarms, "comment", "Tank.Vessel.Rising").is_empty()
    });
    let by = |kind: &str, path: &str| -> Vec<(Value, Value)> {
        events(&log, kind, path)
            .into_iter()
            .map(|event| (event["user"].clone(), event["detail"].clone()))
            .collect()
    };
    assert_eq!(
        by("comment", "Tank.Vessel.Rising"),
        [(
            json!("operator"),
            json!("Rises fast after each setpoint step")
        )],
        "Try it: the comment with its user"
    );
    for (kind, path, user) in [
        ("acknowledged", "Tank.Vessel.High", "operator"),
        ("shelved", "Tank.Vessel.High", "operator"),
        ("unshelved", "Tank.Vessel.High", "operator"),
        ("out-of-service", "Tank.Vessel.High", "engineer"),
        ("in-service", "Tank.Vessel.High", "engineer"),
        ("acknowledged", "Tank.Vessel.HighHigh", "operator"),
        ("acknowledged", "Tank.Vessel.Low", "operator"),
    ] {
        assert!(
            by(kind, path).iter().any(|(who, _)| who == user),
            "step 14: the event log names {user} for {kind} of {path}: {}",
            log["events"]
        );
    }
    for path in [
        "Tank.Vessel.High",
        "Tank.Vessel.HighHigh",
        "Tank.Vessel.Low",
    ] {
        assert!(
            !events(&log, "raised", path).is_empty() && !events(&log, "cleared", path).is_empty(),
            "step 14: the event log holds the transitions of {path}: {}",
            log["events"]
        );
    }
}

#[test]
fn tutorial_24_try_it_the_rise_alarm_alarms_in_auto_without_its_suppression() {
    // examples/tutorials/24_hmi_alarms/README.md, the last Try-it: with `Suppressed := FALSE`, the
    // setpoint 2.6 m in Auto opens the valve so far that the level rises faster than 0.05 m/s;
    // after its on-delay of 2 s, about 2.5 s after the setpoint in the README's run, T-101 level
    // rising fast comes in on the active list, a Low alarm that does not sound, and it clears
    // about 4 s later as the controller's rise slows. Catches a README edit that does not compile
    // and a rise alarm that the controller's own setpoint step does not raise.
    let runtime = ExampleRuntime::new("hmi_tank_level")
        .edit_source("src/Main.st", "Suppressed := Auto,", "Suppressed := FALSE,")
        .web()
        .start();
    let operator = Display::log_in(&runtime, "operator");
    let start = operator.alarms_when(&runtime, "the first alarm read", |alarms| {
        alarms["alarms"]["active"].is_array()
    });
    assert_eq!(
        (listed(&start, "active"), listed(&start, "suppressed")),
        (Vec::<String>::new(), Vec::<String>::new()),
        "nothing suppressed, nothing active before the step"
    );

    operator.command("setpoint-1", "write", Some(json!(2.6)));
    let (written, _) = first_scan(
        &runtime,
        STEP,
        "the setpoint applied",
        &["Tank.Setpoint"],
        |values| values[0] == "2.6",
        |_, _| {},
    );
    let (raised, _) = first_scan(
        &runtime,
        STEP,
        "the rise alarm",
        &["Tank.Vessel.Rising.Active"],
        |values| values[0] == "true",
        |_, _| {},
    );
    assert!(
        (2.0..=3.5).contains(&(raised - written)),
        "about 2.5 s after the setpoint in the README's run: {}",
        raised - written
    );
    let alarms = operator.alarms_when(&runtime, "the rise alarm listed", |alarms| {
        entry(alarms, "active", "Tank.Vessel.Rising").is_some()
    });
    let rising = entry(&alarms, "active", "Tank.Vessel.Rising").expect("listed");
    assert_eq!(
        (
            &rising["priority"],
            &rising["sound"],
            &rising["unacknowledged"]
        ),
        (&json!("low"), &json!("none"), &json!(true)),
        "a Low alarm that does not sound: {rising}"
    );
    let (gone, _) = first_scan(
        &runtime,
        STEP,
        "the rise alarm clears",
        &["Tank.Vessel.Rising.Active"],
        |values| values[0] == "false",
        |_, _| {},
    );
    assert!(
        (3.0..=6.0).contains(&(gone - raised)),
        "it clears about 4 s later as the rise slows: {}",
        gone - raised
    );
}
