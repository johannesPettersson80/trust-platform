//! Reference host for the portable controller. Each load owns an independent Wasm store.

use anyhow::{bail, ensure, Context, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use wasmi::{
    Config, Engine, Instance, Linker, Memory, Module, Store, StoreLimits, StoreLimitsBuilder,
};

use super::{Adapter, NativeError};

fn writable_ranges(description: &Value, size: usize) -> Result<Vec<std::ops::Range<usize>>> {
    let images = description["areas"].as_array().context("missing areas")?;
    let tags = description["variables"]
        .as_array()
        .context("missing variables")?;
    let inputs = tags
        .iter()
        .filter(|v| v["dir"] == "in" && v.get("address").is_none() && v["constant"] != true);
    images
        .iter()
        .filter(|area| area["name"] == "inputs" || area["name"] == "markers")
        .chain(inputs)
        .map(|cell| {
            let start = usize::try_from(cell["at"].as_u64().context("missing start")?)?;
            let length = usize::try_from(cell["bytes"].as_u64().context("missing width")?)?;
            let end = start.checked_add(length).context("invalid write range")?;
            ensure!(end <= size, "write range outside memory");
            Ok(start..end)
        })
        .collect()
}

struct Guest {
    store: Store<StoreLimits>,
    instance: Instance,
    memory: Memory,
}

impl Guest {
    fn new(bytes: &[u8], adapter: Adapter) -> Result<Self> {
        ensure!(bytes.len() <= 16 * 1024 * 1024, "controller exceeds 16 MiB");
        let mut config = Config::default();
        config
            .consume_fuel(true)
            .wasm_bulk_memory(false)
            .wasm_multi_memory(false)
            .wasm_reference_types(false)
            .wasm_multi_value(false)
            .wasm_tail_call(false)
            .wasm_sign_extension(false)
            .wasm_saturating_float_to_int(false);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, bytes)?;
        let limits = StoreLimitsBuilder::new()
            .memory_size(64 * 1024 * 1024)
            .memories(1)
            .table_elements(65536)
            .tables(1)
            .build();
        let mut store = Store::new(&engine, limits);
        store.limiter(|limits| limits);
        store.set_fuel(1_000_000)?;
        let mut linker = Linker::new(&engine);
        if adapter == Adapter::Oip {
            linker.func_wrap("oip", "now_ns", || 0i64)?;
            linker.func_wrap(
                "oip",
                "fault",
                |_: i32, _: i32, _: i32| -> Result<(), wasmi::Error> {
                    Err(wasmi::Error::new("controller fault during inspection"))
                },
            )?;
        }
        let instance = linker.instantiate_and_start(&mut store, &module)?;
        let memory = instance
            .get_memory(&store, "memory")
            .context("missing memory")?;
        let version = match adapter {
            Adapter::Portable => {
                instance.get_typed_func::<(), i32>(&store, "trust_init")?;
                instance.get_typed_func::<i64, i32>(&store, "trust_begin")?;
                instance.get_typed_func::<i32, i32>(&store, "trust_run_task")?;
                instance.get_typed_func::<(), i32>(&store, "trust_end")?;
                for name in [
                    "trust_fault_code",
                    "trust_fault_stmt",
                    "trust_fault_task",
                    "trust_fault_entry",
                ] {
                    instance.get_typed_func::<(), i32>(&store, name)?;
                }
                "trust_interface"
            }
            Adapter::Oip => {
                instance.get_typed_func::<(), ()>(&store, "oip_init")?;
                instance.get_typed_func::<i32, ()>(&store, "oip_run_task")?;
                "oip_interface"
            }
        };
        let interface = instance.get_typed_func::<(), i32>(&store, version)?;
        ensure!(
            interface.call(&mut store, ())? == 1,
            "unsupported {version} version"
        );
        Ok(Self {
            store,
            instance,
            memory,
        })
    }

    fn get(&mut self, name: &str) -> Result<u32> {
        let function = self.instance.get_typed_func::<(), u32>(&self.store, name)?;
        Ok(function.call(&mut self.store, ())?)
    }
}

pub(super) fn inspect(bytes: &[u8], adapter: Adapter) -> Result<(u32, u32), NativeError> {
    let verify = || -> Result<_> {
        let mut guest = Guest::new(bytes, adapter)?;
        let base = guest.get("trust_data")?;
        let length = u32::try_from(guest.memory.data_size(&guest.store))?;
        Ok((base, length))
    };
    verify().map_err(|error| NativeError::Module(format!("WebAssembly: {error:#}")))
}

/// A cold-started version 1 portable controller, independent of the simulator.
pub struct Controller {
    guest: Guest,
    task_count: usize,
    writable: Vec<std::ops::Range<usize>>,
    failed: bool,
}

impl Controller {
    /// Verify the pair, create private memory and perform cold initialization.
    ///
    /// # Errors
    ///
    /// Returns an error for an incompatible interface, invalid module, mismatched digest or cold fault.
    pub fn load(bytes: &[u8], description: &Value) -> Result<Self> {
        ensure!(
            description["trust"] == 1,
            "unsupported controller description"
        );
        let expected = hex::encode(Sha256::digest(bytes));
        ensure!(
            description["module"].as_str() == Some(&expected),
            "controller digest mismatch"
        );
        ensure!(
            bytes.ends_with(&super::manifest::layout_section(description)),
            "controller layout mismatch"
        );
        let task_count = description["tasks"]
            .as_array()
            .context("missing tasks")?
            .len();
        ensure!(task_count > 0, "empty controller task list");
        let guest = Guest::new(bytes, Adapter::Portable)?;
        ensure!(
            description["memoryBytes"] == guest.memory.data_size(&guest.store),
            "wrong memory size"
        );
        let writable = writable_ranges(description, guest.memory.data_size(&guest.store))?;
        let mut controller = Self {
            guest,
            task_count,
            writable,
            failed: false,
        };
        controller.guest.store.set_fuel(100_000_000)?;
        let result = controller.guest.get("trust_init")?;
        controller.check(i32::try_from(result)?)?;
        Ok(controller)
    }

    fn check(&mut self, code: i32) -> Result<()> {
        if code < 0 {
            bail!("controller rejected the request ({code})");
        }
        if code > 0 {
            self.failed = true;
            let task = self.guest.get("trust_fault_task")?;
            let entry = self.guest.get("trust_fault_entry")?;
            let statement = self.guest.get("trust_fault_stmt")?;
            bail!("truST fault {code}, task {task}, entry {entry}, statement {statement}");
        }
        Ok(())
    }

    /// The current memory, indexed by the byte offsets of the description.
    #[must_use]
    pub fn memory(&self) -> &[u8] {
        self.guest.memory.data(&self.guest.store)
    }

    /// Write a caller-supplied byte range before a cycle.
    ///
    /// # Errors
    ///
    /// Rejects writes outside inputs and markers, empty writes and writes after a fault.
    pub fn write(&mut self, at: usize, bytes: &[u8]) -> Result<()> {
        ensure!(!self.failed, "restart required");
        let end = at.checked_add(bytes.len()).context("invalid write range")?;
        ensure!(
            !bytes.is_empty() && self.writable.iter().any(|r| r.start <= at && end <= r.end),
            "write outside controller inputs and markers"
        );
        self.guest.memory.write(&mut self.guest.store, at, bytes)?;
        Ok(())
    }

    /// Run the selected tasks once in the specified order with a single input sample and publication.
    ///
    /// # Errors
    ///
    /// Reports an invalid index or time, a program fault with its location, or a Wasm trap.
    pub fn cycle(&mut self, now_ns: i64, tasks: &[u32]) -> Result<()> {
        ensure!(!self.failed, "restart required");
        ensure!(
            tasks.iter().all(|i| (*i as usize) < self.task_count),
            "invalid task index"
        );
        self.guest.store.set_fuel(100_000_000)?;
        let begin = self
            .guest
            .instance
            .get_typed_func::<i64, i32>(&self.guest.store, "trust_begin")?;
        let run = self
            .guest
            .instance
            .get_typed_func::<u32, i32>(&self.guest.store, "trust_run_task")?;
        let end = self
            .guest
            .instance
            .get_typed_func::<(), i32>(&self.guest.store, "trust_end")?;
        self.failed = true;
        let code = begin.call(&mut self.guest.store, now_ns)?;
        if code < 0 {
            self.failed = false;
        }
        self.check(code)?;
        for &task in tasks {
            let code = run.call(&mut self.guest.store, task)?;
            self.check(code)?;
        }
        let code = end.call(&mut self.guest.store, ())?;
        self.check(code)?;
        self.failed = false;
        Ok(())
    }
}
