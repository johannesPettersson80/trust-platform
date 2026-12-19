//! Decode the saved request-order JSONL replies of the native simulator.
//! A queued write is not evidence that the program sampled that value.

use std::io::BufRead;

use serde::de::DeserializeOwned;
use serde_json::Value;

use super::Row;

pub(super) fn read(input: impl BufRead) -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    let mut warm = false;
    let mut writes = 0;
    let mut reads = None;
    let mut advanced = None;
    for (index, line) in input.lines().enumerate() {
        let reply: Value =
            serde_json::from_str(&line.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let id = index + 1;
        if reply["id"] != id || reply["ok"] != true {
            return Err(format!("missing or failed host reply {id}"));
        }
        let result = &reply["result"];
        match (advanced, reads.as_ref()) {
            (None, _) if result["status"] == "queued" && writes < 2 => writes += 1,
            (None, _) if result["status"] == "restart queued" && !warm && writes == 0 => {
                warm = true;
            }
            (None, _) if result["cycles"] == 1 && result["state"] == "running" => {
                let first_warm = warm && rows.last().is_some_and(|r: &Row| !r.warm);
                if writes != 2 && !(first_warm && writes == 0) {
                    return Err(format!("incomplete input pair before reply {id}"));
                }
                writes = 0;
                let time = rows.len() as u64 * 50_000_000;
                if result["time_ns"] != time {
                    return Err(format!("unexpected host advance at reply {id}"));
                }
                advanced = Some(time);
            }
            (Some(time), None)
                if result["quality"] == "good"
                    && result["state"] == "running"
                    && result["time_ns"] == time
                    && result["values"].is_array() =>
            {
                reads = Some(result.clone());
            }
            (Some(time), Some(values)) => {
                rows.push(sample(warm, time, values, &result["snapshot"])?);
                reads = None;
                advanced = None;
            }
            _ => return Err(format!("unexpected or out-of-order host reply {id}")),
        }
    }
    // The scenario chooses whether a restart is required. A restart
    // acknowledgement with no completed scan is never a complete run.
    if advanced.is_some() || writes != 0 || rows.last().is_none_or(|row| row.warm != warm) {
        return Err("incomplete host trace".into());
    }
    Ok(rows)
}

fn unique<'a>(list: &'a Value, key: &str, name: &str) -> Result<&'a Value, String> {
    let mut items = list
        .as_array()
        .ok_or("missing observation list")?
        .iter()
        .filter(|entry| entry[key] == name);
    let value = items.next().ok_or_else(|| format!("missing {name}"))?;
    if items.next().is_some() {
        return Err(format!("ambiguous {name}"));
    }
    Ok(value)
}

fn field<T: DeserializeOwned>(values: &Value, path: &str) -> Result<T, String> {
    let entry = unique(values, "path", path)?;
    let expected = if entry["value"].is_boolean() {
        "BOOL"
    } else {
        "DINT"
    };
    if entry["type"] != expected {
        return Err(format!("wrong type for {path}"));
    }
    serde_json::from_value(entry["value"].clone()).map_err(|e| format!("{path} {e}"))
}

fn nested_pair<T: DeserializeOwned>(
    values: &Value,
    field_name: &str,
) -> Result<Option<[T; 2]>, String> {
    let paths = ["P1", "P2"].map(|root| format!("{root}.Counter.{field_name}"));
    let present = values
        .as_array()
        .ok_or("missing values")?
        .iter()
        .any(|value| paths.iter().any(|path| value["path"] == *path));
    if !present {
        return Ok(None);
    }
    Ok(Some([field(values, &paths[0])?, field(values, &paths[1])?]))
}

fn sample(warm: bool, time: u64, read: &Value, image: &Value) -> Result<Row, String> {
    let scan = read["scan"].as_u64().ok_or("missing scan")?;
    if image["scan"] != scan {
        return Err(format!("image and variables disagree at scan {scan}"));
    }
    let v = &read["values"];
    let inputs = [field(v, "P1.Pulse")?, field(v, "P2.Pulse")?];
    let outputs = [field(v, "P1.CountNonZero")?, field(v, "P2.CountNonZero")?];
    check_pair(&image["inputs"], scan, "%IX0", "Pulse", inputs)?;
    check_pair(&image["outputs"], scan, "%QX0", "CountNonZero", outputs)?;
    Ok(Row {
        warm,
        activation: scan.checked_add(1).ok_or("scan overflow")?,
        entry_ns: time,
        exit_ns: time,
        discarded: 0,
        count: nested_pair(v, "Count")?,
        last_enable: nested_pair(v, "LastEnable")?,
        inputs,
        outputs,
        totals: [field(v, "P1.Total")?, field(v, "P2.Total")?],
        seen: [field(v, "P1.Seen")?, field(v, "P2.Seen")?],
        roots: [
            field(v, "Zeta.Calls")?,
            field(v, "P1.Calls")?,
            field(v, "P2.Calls")?,
        ],
        nested: [
            field(v, "P1.Counter.NestedCalls")?,
            field(v, "P2.Counter.NestedCalls")?,
        ],
    })
}

fn check_pair(
    points: &Value,
    scan: u64,
    prefix: &str,
    member: &str,
    values: [bool; 2],
) -> Result<(), String> {
    for (index, value) in values.iter().enumerate() {
        let address = format!("{prefix}.{index}");
        let point = unique(points, "address", &address)?;
        if point["name"] != format!("P{}.{member}", index + 1) {
            return Err(format!("wrong binding at scan {scan} on {address}"));
        }
        if point["forced"] != false
            || point["valueType"] != "BOOL"
            || point["value"] != format!("Bool({value})")
        {
            return Err(format!("image disagrees at scan {scan} on {address}"));
        }
    }
    Ok(())
}

#[test]
fn coincident_low_samples_cannot_hide_swapped_input_labels() {
    let mut points = serde_json::json!([
        {"address":"%IX0.0", "name":"P1.Pulse", "valueType":"BOOL", "value":"Bool(false)", "forced":false},
        {"address":"%IX0.1", "name":"P2.Pulse", "valueType":"BOOL", "value":"Bool(false)", "forced":false}
    ]);
    check_pair(&points, 0, "%IX0", "Pulse", [false; 2]).unwrap();
    points[0]["name"] = "P2.Pulse".into();
    points[1]["name"] = "P1.Pulse".into();
    assert_eq!(
        check_pair(&points, 0, "%IX0", "Pulse", [false; 2]).unwrap_err(),
        "wrong binding at scan 0 on %IX0.0"
    );
}
