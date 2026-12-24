//! What a project's program reaches of other controllers, servers and devices (specification 44
//! §8.8): its ADS, OPC UA, EtherNet/IP and S7 clients, and what `[runtime.sockets]` lets its socket
//! blocks reach. trust-runtime and the Simulator both start them here, so that a project connects
//! to the same devices in both.

use std::time::Duration;

use super::CompiledRuntime;
use crate::ads::{AdsConnectionConfig, AdsTransport};
use crate::config::RuntimeBundle;
use crate::error::RuntimeError;
use crate::opcua::{OpcUaClientConnectionConfig, OpcUaClientTransport};

impl CompiledRuntime {
    /// Starts every client that the `runtime.toml` of `project` turns on. Their points bind this
    /// program's globals, and the workers connect with its first scans.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidConfig`] for a point that the program does not hold or whose type
    /// does not fit and for a client that this build does not have, and
    /// [`RuntimeError::IoTransport`] for a worker that does not start.
    pub fn start_project_clients(&mut self, project: &RuntimeBundle) -> Result<(), RuntimeError> {
        self.set_socket_allow_list(project.runtime.sockets.clone());
        self.start_ads_client(project)?;
        self.start_enip_client(project)?;
        self.start_opcua_client(project)?;
        self.start_s7_client(project)
    }

    /// Checks that this program has every global that the clients of `project` read and write, each with a
    /// type that fits, as [`Self::start_project_clients`] binds them, and starts none of them: a program
    /// is installed only with clients that it can run with (specification 34 §11.2).
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidConfig`] for the first point that the program does not hold or whose type
    /// does not fit, and for a client that this build does not have.
    pub fn check_project_clients(&self, project: &RuntimeBundle) -> Result<(), RuntimeError> {
        let runtime = &project.runtime;
        let names = self.names();
        #[cfg(not(feature = "ads-wire"))]
        in_this_build(!runtime.ads.enabled, "runtime.ads", "ads-wire")?;
        #[cfg(not(feature = "opcua-wire"))]
        in_this_build(
            !runtime.opcua_client.enabled,
            "runtime.opcua_client",
            "opcua-wire",
        )?;
        if runtime.ads.enabled {
            let config = loaded(project.ads.as_ref(), "runtime.ads", "ADS client")?;
            for connection in &config.connections {
                crate::ads::resolve_compiled_bindings(&names, &connection.points)
                    .map_err(|error| refused("ADS connection", &connection.route.name, &error))?;
            }
        }
        if runtime.enip.enabled {
            let config = loaded(project.enip.as_ref(), "runtime.enip", "EtherNet/IP")?;
            for connection in &config.connections {
                crate::enip::resolve(&names, &connection.points)
                    .map_err(|why| refused("EtherNet/IP connection", &connection.name, &why))?;
            }
        }
        if runtime.opcua_client.enabled {
            let config = project.opcua_client.as_ref();
            for connection in &loaded(config, "runtime.opcua_client", "OPC UA client")?.connections
            {
                crate::opcua::resolve_compiled_opcua_client_bindings(&names, connection)?;
            }
        }
        if runtime.s7.enabled {
            for connection in &loaded(project.s7.as_ref(), "runtime.s7", "S7")?.connections {
                crate::s7::resolve_bindings(&names, connection)?;
            }
        }
        Ok(())
    }

    #[cfg(feature = "ads-wire")]
    fn start_ads_client(&mut self, project: &RuntimeBundle) -> Result<(), RuntimeError> {
        self.start_ads_client_with(project, |connection| {
            Ok(crate::ads::HostAdsClient::new(connection.route.clone()))
        })
    }

    #[cfg(not(feature = "ads-wire"))]
    fn start_ads_client(&mut self, project: &RuntimeBundle) -> Result<(), RuntimeError> {
        in_this_build(!project.runtime.ads.enabled, "runtime.ads", "ads-wire")
    }

    /// Starts the ADS connections of `project`, each over the transport that `transport` gives it.
    ///
    /// # Errors
    ///
    /// As [`Self::start_project_clients`].
    pub fn start_ads_client_with<T, F>(
        &mut self,
        project: &RuntimeBundle,
        mut transport: F,
    ) -> Result<(), RuntimeError>
    where
        T: AdsTransport + Send + 'static,
        F: FnMut(&AdsConnectionConfig) -> Result<T, RuntimeError>,
    {
        let settings = &project.runtime.ads;
        if !settings.enabled {
            return Ok(());
        }
        let config = loaded(project.ads.as_ref(), "runtime.ads", "ADS client")?;
        self.set_ads_deployed_config_hash(project.ads_config_hash.clone());
        let tick = worker_tick(settings.worker_tick_interval);
        for connection in &config.connections {
            let transport = transport(connection)?;
            self.start_ads_connection(connection, transport, tick)?;
        }
        Ok(())
    }

    /// The EtherNet/IP connections of `enip.toml` (specification 50 §5 items 3 and 4).
    fn start_enip_client(&mut self, project: &RuntimeBundle) -> Result<(), RuntimeError> {
        if !project.runtime.enip.enabled {
            return Ok(());
        }
        let config = loaded(project.enip.as_ref(), "runtime.enip", "EtherNet/IP")?;
        for connection in &config.connections {
            self.start_enip_connection(connection)?;
        }
        Ok(())
    }

    #[cfg(feature = "opcua-wire")]
    fn start_opcua_client(&mut self, project: &RuntimeBundle) -> Result<(), RuntimeError> {
        // Every connection keeps the client's one identity in the project's certificate store,
        // which a restart and a deployment keep (specification 11).
        let pki_dir = crate::opcua::opcua_client_pki_dir(Some(project.root.as_path()));
        self.start_opcua_client_with(project, |_connection| {
            Ok(crate::opcua::OpcUaWireClientTransport::new(pki_dir.clone()))
        })
    }

    #[cfg(not(feature = "opcua-wire"))]
    fn start_opcua_client(&mut self, project: &RuntimeBundle) -> Result<(), RuntimeError> {
        in_this_build(
            !project.runtime.opcua_client.enabled,
            "runtime.opcua_client",
            "opcua-wire",
        )
    }

    /// Starts the OPC UA client connections of `project`, each over the transport that `transport`
    /// gives it.
    ///
    /// # Errors
    ///
    /// As [`Self::start_project_clients`].
    pub fn start_opcua_client_with<T, F>(
        &mut self,
        project: &RuntimeBundle,
        mut transport: F,
    ) -> Result<(), RuntimeError>
    where
        T: OpcUaClientTransport + Send + 'static,
        F: FnMut(&OpcUaClientConnectionConfig) -> Result<T, RuntimeError>,
    {
        let settings = &project.runtime.opcua_client;
        if !settings.enabled {
            return Ok(());
        }
        let config = loaded(
            project.opcua_client.as_ref(),
            "runtime.opcua_client",
            "OPC UA client",
        )?;
        self.reset_opcua_client_connections()?;
        self.set_opcua_client_deployed_config_hash(project.opcua_client_config_hash.clone());
        let tick = worker_tick(settings.poll_interval);
        for connection in &config.connections {
            let transport = transport(connection)?;
            self.start_opcua_client_connection(connection, transport, tick)?;
        }
        Ok(())
    }

    /// The connections of `s7.toml` (specification 51 §4).
    fn start_s7_client(&mut self, project: &RuntimeBundle) -> Result<(), RuntimeError> {
        if !project.runtime.s7.enabled {
            return Ok(());
        }
        self.start_s7_connections(loaded(project.s7.as_ref(), "runtime.s7", "S7")?)
    }
}

/// The configuration that `section` turns on, which was loaded with the project.
fn loaded<'a, T>(config: Option<&'a T>, section: &str, what: &str) -> Result<&'a T, RuntimeError> {
    config.ok_or_else(|| {
        RuntimeError::InvalidConfig(
            format!("{section}.enabled=true but no {what} config was loaded").into(),
        )
    })
}

/// The refusal of the connection `name`, whose points do not fit the program.
fn refused(what: &str, name: &str, why: &dyn std::fmt::Display) -> RuntimeError {
    RuntimeError::InvalidConfig(format!("{what} '{name}': {why}").into())
}

/// Refuses a client that `section` turns on in a build without `feature`.
#[cfg(not(all(feature = "ads-wire", feature = "opcua-wire")))]
fn in_this_build(off: bool, section: &str, feature: &str) -> Result<(), RuntimeError> {
    if off {
        return Ok(());
    }
    Err(RuntimeError::InvalidConfig(
        format!("{section}.enabled=true requires trust-runtime built with feature '{feature}'")
            .into(),
    ))
}

/// How often a client's worker looks for work.
fn worker_tick(interval: crate::value::Duration) -> Duration {
    Duration::from_millis(u64::try_from(interval.as_millis()).unwrap_or(20))
}
