fn expect_wan_allow_write_rules(
    key: &str,
    value: &serde_json::Value,
) -> Result<Vec<RuntimeCloudWanAllowRule>, String> {
    let values = value
        .as_array()
        .ok_or_else(|| config_type_error(key, "array of {action,target} objects"))?;
    let mut output = Vec::with_capacity(values.len());
    for (index, item) in values.iter().enumerate() {
        let Some(entry) = item.as_object() else {
            return Err(config_value_error(
                key,
                &format!("entry {index} must be an object"),
            ));
        };
        if let Some(unknown) = entry
            .keys()
            .find(|field| !matches!(field.as_str(), "action" | "target"))
        {
            return Err(config_value_error(
                key,
                &format!("entry {index} has unknown field '{unknown}'"),
            ));
        }
        let action = entry
            .get("action")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| config_value_error(key, &format!("entry {index} requires action")))?;
        let target = entry
            .get("target")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| config_value_error(key, &format!("entry {index} requires target")))?;
        output.push(RuntimeCloudWanAllowRule {
            action: SmolStr::new(action),
            target: SmolStr::new(target),
        });
    }
    Ok(output)
}

fn expect_link_preference_rules(
    key: &str,
    value: &serde_json::Value,
) -> Result<Vec<RuntimeCloudLinkPreferenceRule>, String> {
    let values = value
        .as_array()
        .ok_or_else(|| config_type_error(key, "array of {source,target,transport} objects"))?;
    let mut output = Vec::with_capacity(values.len());
    for (index, item) in values.iter().enumerate() {
        let Some(entry) = item.as_object() else {
            return Err(config_value_error(
                key,
                &format!("entry {index} must be an object"),
            ));
        };
        if let Some(unknown) = entry
            .keys()
            .find(|field| !matches!(field.as_str(), "source" | "target" | "transport"))
        {
            return Err(config_value_error(
                key,
                &format!("entry {index} has unknown field '{unknown}'"),
            ));
        }
        let source = entry
            .get("source")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| config_value_error(key, &format!("entry {index} requires source")))?;
        let target = entry
            .get("target")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| config_value_error(key, &format!("entry {index} requires target")))?;
        let transport_raw = entry
            .get("transport")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| config_value_error(key, &format!("entry {index} requires transport")))?;
        let transport = RuntimeCloudPreferredTransport::parse(transport_raw)
            .map_err(|error| config_value_error(key, &error.to_string()))?;
        output.push(RuntimeCloudLinkPreferenceRule {
            source: SmolStr::new(source),
            target: SmolStr::new(target),
            transport,
        });
    }
    Ok(output)
}

/// The lists after a `config.set` of `key`, `sockets.connect` or `sockets.listen`, whose value is
/// the whole list, and the key's name: the other list stays as it is (specification 49 §3 item 5).
fn changed_socket_lists(
    key: &str,
    value: &serde_json::Value,
    current: &trust_runtime_core::sockets::SocketAllowList,
) -> Result<(trust_runtime_core::sockets::SocketAllowList, &'static str), String> {
    use trust_runtime_core::sockets::SocketAllowList;
    if key == "sockets.connect" {
        let connect = expect_connect_entries(key, value)?;
        let lists = SocketAllowList::new(connect, current.listen().to_vec());
        Ok((lists, "sockets.connect"))
    } else {
        let listen = expect_listen_entries(key, value)?;
        let lists = SocketAllowList::new(current.connect().to_vec(), listen);
        Ok((lists, "sockets.listen"))
    }
}

/// `sockets.connect`'s value: the whole list, each entry a text `<host>:<port>`, read as
/// `runtime.toml` reads it (specification 49 §3 item 5).
fn expect_connect_entries(
    key: &str,
    value: &serde_json::Value,
) -> Result<Vec<trust_runtime_core::sockets::ConnectEntry>, String> {
    let entries = value
        .as_array()
        .ok_or_else(|| config_type_error(key, "array of strings"))?;
    entries
        .iter()
        .map(|entry| {
            match entry.as_str() {
                Some(text) => crate::config::connect_entry(text),
                None => Err((
                    entry.to_string(),
                    trust_runtime_core::sockets::EntryError::MissingPort,
                )),
            }
            .map_err(|(shown, error)| socket_entry_refused(key, &shown, &error))
        })
        .collect()
}

/// `sockets.listen`'s value: the whole list, each entry a port or a text
/// `<IPv4 address>:<port>`, read as `runtime.toml` reads it (specification 49 §3 item 5).
fn expect_listen_entries(
    key: &str,
    value: &serde_json::Value,
) -> Result<Vec<trust_runtime_core::sockets::ListenEntry>, String> {
    let entries = value
        .as_array()
        .ok_or_else(|| config_type_error(key, "array of ports and strings"))?;
    entries
        .iter()
        .map(|entry| {
            let entry = if let Some(text) = entry.as_str() {
                crate::config::ListenValue::Text(text)
            } else if let Some(port) = entry.as_i64() {
                crate::config::ListenValue::Port(port)
            } else {
                crate::config::ListenValue::Other(entry.to_string())
            };
            crate::config::listen_entry(entry)
                .map_err(|(shown, error)| socket_entry_refused(key, &shown, &error))
        })
        .collect()
}

/// The refusal of a list's entry `shown`: `invalid config value for '<key>': entry <shown>: <what
/// to write instead>` (specification 49 §3 item 5).
fn socket_entry_refused(
    key: &str,
    shown: &str,
    error: &trust_runtime_core::sockets::EntryError,
) -> String {
    config_value_error(key, &format!("entry {shown}: {error}"))
}
