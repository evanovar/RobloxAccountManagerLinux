use evanovar_ram::platform::memory::{pss, report};

#[test]
fn measure_manager() {
    let pid = std::process::id();
    assert!(pss(pid).is_some_and(|size| size > 0));
    let summary = report(vec![("Manager".into(), pid), ("Closed".into(), u32::MAX)]);
    assert!(summary.contains("MiB") && summary.contains("Unavailable"));
}
