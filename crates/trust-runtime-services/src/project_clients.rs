//! What `program.install` brings of a project beside its program and the program's record
//! (specification 34 §11.2, "A computer takes the project's clients"): the files of the clients of
//! other controllers and servers that the project turns on, and what its program may reach. The
//! tool that sends the request and the runtime that takes it use the same members here.

use alloc::borrow::ToOwned as _;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use serde_json::{json, Map, Value};

use crate::protocol::ControlResponse;
use crate::status::invalid_params;

/// A client of other controllers or servers, which keeps its connections in a file of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectClient {
    /// The connections to Siemens S7 controllers (specification 51).
    S7,
    /// The connections to Rockwell Logix controllers over EtherNet/IP (specification 50).
    Enip,
    /// The connections to `TwinCAT` controllers over ADS.
    Ads,
    /// The connections to OPC UA servers.
    OpcUaClient,
}

impl ProjectClient {
    /// Every client, in the order in which a reply lists them.
    pub const ALL: [Self; 4] = [Self::S7, Self::Enip, Self::Ads, Self::OpcUaClient];

    /// The client's name in the request and in the reply, which is that of its table
    /// `[runtime.<name>]`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::S7 => "s7",
            Self::Enip => "enip",
            Self::Ads => "ads",
            Self::OpcUaClient => "opcua_client",
        }
    }
}

/// The lists of a project's `[runtime.sockets]`, each entry as `runtime.toml` writes it
/// (specification 49 §3).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SocketLists {
    /// The addresses that the program may connect and send to.
    pub connect: Vec<Value>,
    /// The ports that the program may listen on.
    pub listen: Vec<Value>,
}

/// What an install brings of its project beside the program's record.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectClients {
    /// The text of the file of each client that the project turns on, in the order of
    /// [`ProjectClient::ALL`]. `None` changes no client.
    pub files: Option<Vec<(ProjectClient, String)>>,
    /// What the program may reach. `None` leaves it as it is.
    pub sockets: Option<SocketLists>,
}

impl ProjectClients {
    /// The members `clients` and `sockets` of an install with the parameters `params`.
    ///
    /// # Errors
    ///
    /// `invalid params` with the member that is not as specification 34 §11.2 writes it.
    pub(crate) fn of_request(id: u64, params: &Value) -> Result<Self, ControlResponse> {
        let refused = |error: String| invalid_params(id, &error);
        Ok(Self {
            files: params
                .get("clients")
                .map(files)
                .transpose()
                .map_err(refused)?,
            sockets: params
                .get("sockets")
                .map(socket_lists)
                .transpose()
                .map_err(refused)?,
        })
    }

    /// Writes these members into the parameters of an install, as the tool sends them.
    pub fn write_to(&self, params: &mut Map<String, Value>) {
        if let Some(files) = &self.files {
            let files: Map<String, Value> = files
                .iter()
                .map(|(client, text)| (client.name().to_owned(), json!(text)))
                .collect();
            params.insert("clients".to_owned(), Value::Object(files));
        }
        if let Some(SocketLists { connect, listen }) = &self.sockets {
            let lists = json!({ "connect": connect, "listen": listen });
            params.insert("sockets".to_owned(), lists);
        }
    }
}

/// The member `clients`: the text of the file of each client, under the client's name.
fn files(member: &Value) -> Result<Vec<(ProjectClient, String)>, String> {
    let member = member.as_object().ok_or("clients must be an object")?;
    let known = |name: &String| {
        ProjectClient::ALL
            .iter()
            .any(|client| client.name() == name)
    };
    if let Some(unknown) = member.keys().find(|name| !known(name)) {
        return Err(format!(
            "clients.{unknown} is not s7, enip, ads or opcua_client"
        ));
    }
    let given = ProjectClient::ALL
        .into_iter()
        .filter_map(|client| Some((client, member.get(client.name())?)));
    given
        .map(|(client, text)| match text.as_str() {
            Some(text) => Ok((client, text.to_owned())),
            None => Err(format!("clients.{} must be a string", client.name())),
        })
        .collect()
}

/// The member `sockets`: the lists `connect` and `listen`, whose entries the runtime's own loader
/// checks. A list that is left out is empty, as in `runtime.toml`.
fn socket_lists(member: &Value) -> Result<SocketLists, String> {
    let member = member.as_object().ok_or("sockets must be an object")?;
    let list = |name: &str| match member.get(name) {
        None => Ok(Vec::new()),
        Some(Value::Array(entries)) => Ok(entries.clone()),
        Some(_) => Err(format!("sockets.{name} must be a list")),
    };
    if let Some(unknown) = member
        .keys()
        .find(|name| !["connect", "listen"].contains(&name.as_str()))
    {
        return Err(format!("sockets.{unknown} is not connect or listen"));
    }
    Ok(SocketLists {
        connect: list("connect")?,
        listen: list("listen")?,
    })
}

#[cfg(test)]
mod tests;
