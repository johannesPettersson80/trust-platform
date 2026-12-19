//! A refused change must not remove the running program's library instances.

use super::*;
use trust_runtime::harness::SourceFile;
use trust_runtime::native::{build_with_conversions, Options, Target, Toolchain};
use trust_runtime::stdlib::conversions::ConversionProfile;

/// Specifications 44 §12.1 and 49 §4. The accepted-change control in the parent
/// module drops the port when the library goes away. A refused change must
/// leave the original client on tcp_server:Main.s1 able to deliver data.
#[test]
fn rule_refusal_preserves_live_library_state() {
    let work = trust_test_support::unique_temp_path("change-without-server");
    let candidate = build_with_conversions(
        &[SourceFile::new(WITHOUT_COMM)],
        &[],
        &Options {
            target: Target::this_cpu().expect("a computer target"),
            hooks: true,
        },
        ConversionProfile::Codesys,
        &Toolchain::find().expect("the native toolchain"),
        &work,
    )
    .expect("the replacement builds");
    let _ = std::fs::remove_dir_all(&work);

    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[entry(port)]);
        plc.listen(1, port)?;
        let mut client = plc.serve("s1", port)?;
        let error = plc
            .harness
            .runtime_mut()
            .apply_online_change_bytes(&candidate.image)
            .expect_err("a running IEC program cannot switch to CODESYS");
        let detail = error.to_string();
        assert!(
            detail.contains("codesys") && detail.contains("iec"),
            "{detail}"
        );
        plc.scan();
        assert!(plc.bool("s1.Connected"));
        assert!(still_open(&mut client));
        client
            .write_all(&[5, 6])
            .expect("the original client sends");
        plc.scan_until("the old instance reads both bytes", |plc| {
            plc.count("s1.Received") == 2
        });
        assert_eq!(plc.bytes("Main.rx1", 2), [5, 6]);
        Ok(())
    });
}
