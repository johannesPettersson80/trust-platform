//! What the clients of the runtime send of a scan that an earlier save of the retained values ends
//! (specification 10 §4.7, steps 5 and 6). The MQTT tags have their test beside the broker's stand-in.

use super::*;
use crate::error::RuntimeError;
use crate::retain::RetainStore;
use crate::runtime::RetainSnapshot;

/// A retain store on a full disk.
#[derive(Debug)]
struct FullDisk;

impl RetainStore for FullDisk {
    fn load(&self) -> Result<RetainSnapshot, RuntimeError> {
        Ok(RetainSnapshot::default())
    }

    fn store(&self, _snapshot: &RetainSnapshot) -> Result<(), RuntimeError> {
        Err(RuntimeError::RetainStore("the disk is full".into()))
    }
}

/// Specification 10 §4.7: a scan stages its retained values before its outputs go to the links. `kept`
/// counts the scans and is the setpoint, and its save fails, so that a later scan ends with that error:
/// the device is given the number of that scan by nobody, in 300 ms, which is many times what a value
/// takes to reach it. Catches checklist G896: the outputs of the scan that failed sent by the S7,
/// EtherNet/IP, ADS and OPC UA clients.
#[test]
fn no_client_sends_the_outputs_of_a_scan_that_a_failed_save_ended() {
    for (protocol, mut rig) in [
        ("S7", s7()),
        ("EtherNet/IP", enip()),
        ("ADS", ads()),
        ("OPC UA", opcua()),
    ] {
        rig.exchanges(10, 20);
        rig.change(
            &format!("{GLOBALS} END_VAR VAR_GLOBAL RETAIN kept : DINT := 100;"),
            "kept := kept + 1; shown := speed; setpoint := kept;",
        )
        .expect("the change fits");
        rig.harness
            .runtime_mut()
            .set_retain_store(Some(Box::new(FullDisk)), Some(PlcTime::from_millis(10)))
            .expect("the store is taken");
        let deadline = Instant::now() + WAIT;
        let errors = loop {
            rig.harness.advance_time(PlcTime::from_millis(10));
            let errors = rig.harness.cycle().errors;
            if !errors.is_empty() {
                break errors;
            }
            assert!(Instant::now() < deadline, "{protocol}: no save failed");
            thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(
            errors,
            [RuntimeError::RetainStore("the disk is full".into())]
        );
        let Value::DInt(failed) = rig.global("kept") else {
            panic!("kept is a DINT")
        };
        thread::sleep(Duration::from_millis(300));
        let taken = (rig.taken)().expect("the device was given a setpoint");
        assert!(taken < failed, "{protocol}: {taken} of the scan {failed}");
    }
}
