//! A chip that a thread plays over TCP, for the tests of the tools that set one up (specification 34
//! TARGET-02 and TARGET-04; specification 11, the device settings contract). It keeps settings and a
//! program's state as the firmware does: settings are stored only while the program is stopped, a
//! reset applies them and starts the program, no answer tells a credential, and a chip with a control
//! token asks everybody for it.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use serde_json::{json, Value};

/// Where the credentials are, and the marks that stand in their place.
const CREDENTIALS: [(&str, &str, &str); 2] = [
    ("/network/wifi", "password", "password_set"),
    ("/control", "token", "token_set"),
];

/// What the chip holds.
#[derive(Debug, Default)]
pub struct ChipState {
    /// Which chip it is.
    pub runtime_id: String,
    /// The number of its settings, which every change of them raises.
    pub sequence: u64,
    /// The settings that it uses, with the credentials.
    pub settings: Value,
    /// The settings that it uses after its next reset.
    pub next: Option<Value>,
    /// Whether its program runs.
    pub running: bool,
    /// What its `capabilities` say of its network.
    pub network: Value,
    /// Why it refuses to store settings, when it does.
    pub refuses: Option<String>,
    /// The types of the requests that it answered.
    pub asked: Vec<String>,
}

/// A chip that answers until the test ends.
#[derive(Debug, Clone)]
pub struct FakeChip {
    /// Its address, `127.0.0.1:<port>`.
    pub address: String,
    state: Arc<Mutex<ChipState>>,
}

impl FakeChip {
    /// Starts a chip that holds `state`.
    ///
    /// # Panics
    ///
    /// No local port is free.
    #[must_use]
    pub fn start(state: ChipState) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
        let address = listener.local_addr().expect("an address").to_string();
        let state = Arc::new(Mutex::new(state));
        let served = Arc::clone(&state);
        thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let _ = serve(stream, &served);
            }
        });
        Self { address, state }
    }

    /// Its control endpoint.
    #[must_use]
    pub fn endpoint(&self) -> String {
        format!("tcp://{}", self.address)
    }

    /// What it holds now.
    pub fn state(&self) -> MutexGuard<'_, ChipState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn serve(stream: TcpStream, state: &Mutex<ChipState>) -> std::io::Result<()> {
    let mut writer = stream.try_clone()?;
    for line in BufReader::new(stream).lines() {
        let request: Value = serde_json::from_str(&line?)?;
        let answer = state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .answer(&request);
        writeln!(writer, "{answer}")?;
    }
    Ok(())
}

impl ChipState {
    fn answer(&mut self, request: &Value) -> Value {
        let id = &request["id"];
        let token = self.settings.pointer("/control/token");
        if token.is_some_and(|token| *token != request["auth"]) {
            return json!({
                "id": id, "ok": false, "error": "unauthorized", "error_code": "missing_auth_token"
            });
        }
        let kind = request["type"].as_str().unwrap_or_default();
        self.asked.push(kind.to_owned());
        match self.perform(kind, &request["params"]) {
            Ok(result) => json!({ "id": id, "ok": true, "result": result }),
            Err(error) => json!({ "id": id, "ok": false, "error": error }),
        }
    }

    fn perform(&mut self, kind: &str, params: &Value) -> Result<Value, String> {
        match kind {
            "status" => Ok(json!({
                "state": if self.running { "running" } else { "stopped" },
                "resource": "Controller",
                "runtime_id": self.runtime_id,
                "version": "0.48.0",
                "platform": "esp32c6",
            })),
            "shutdown" => {
                self.running = false;
                Ok(json!({ "status": "stopping" }))
            }
            "device.get" => Ok(json!({ "settings": self.reported(), "sequence": self.sequence })),
            "device.set" | "device.reset" if self.running => Err("the program runs".to_owned()),
            "device.set" => {
                if let Some(reason) = &self.refuses {
                    return Err(reason.clone());
                }
                self.next = Some(self.with_kept(params["settings"].clone())?);
                self.sequence += 1;
                Ok(json!({ "status": "stored", "sequence": self.sequence, "applies": "boot" }))
            }
            "device.reset" => {
                if let Some(next) = self.next.take() {
                    self.settings = next;
                }
                self.running = true;
                Ok(json!({ "status": "resetting" }))
            }
            "capabilities" => Ok(json!({ "network": self.network })),
            _ => Err("unsupported request".to_owned()),
        }
    }

    /// The settings of the next start as `device.get` tells them, with the marks in the place of the
    /// credentials.
    fn reported(&self) -> Value {
        let mut settings = self.next.clone().unwrap_or_else(|| self.settings.clone());
        for (section, key, mark) in CREDENTIALS {
            if let Some(section) = settings.pointer_mut(section).and_then(Value::as_object_mut) {
                let is_set = section.remove(key).is_some();
                section.insert(mark.to_owned(), json!(is_set));
            }
        }
        settings
    }

    /// `settings` with the credentials that a mark says the chip keeps. A stored password belongs to
    /// its network.
    fn with_kept(&self, mut settings: Value) -> Result<Value, String> {
        let stored = self.next.as_ref().unwrap_or(&self.settings);
        let network = |settings: &Value| settings.pointer("/network/wifi/ssid").cloned();
        let same_network = network(&settings) == network(stored);
        for (section, key, mark) in CREDENTIALS {
            let kept = stored.pointer(&format!("{section}/{key}")).cloned();
            let Some(table) = settings.pointer_mut(section).and_then(Value::as_object_mut) else {
                continue;
            };
            if table.remove(mark) != Some(json!(true)) {
                continue;
            }
            if key == "password" && !same_network {
                return Err("network.wifi.password: the chip has none for this network".to_owned());
            }
            let kept = kept.ok_or_else(|| format!("no {key} is stored"))?;
            table.insert(key.to_owned(), kept);
        }
        Ok(settings)
    }
}
