use std::{env, fs, process::Command};

// respect existing allocator settings
pub fn tune(cmd: &mut Command) {
    for (key, value) in [
        ("MALLOC_ARENA_MAX", "4"),
        ("MALLOC_TRIM_THRESHOLD_", "262144"),
    ] {
        if env::var_os(key).is_none() {
            cmd.env(key, value);
        }
    }
}

pub fn pss(pid: u32) -> Option<u64> {
    let rollup = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()?;
    rollup.lines().find_map(|line| {
        line.strip_prefix("Pss:")?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    })
}

pub fn report(processes: Vec<(String, u32)>) -> String {
    let mut total = 0;
    let mut lines = Vec::new();
    for (label, pid) in processes {
        let amount = match pss(pid) {
            Some(kib) => {
                total += kib;
                format!("{:.1} MiB", kib as f64 / 1024.)
            }
            None => "Unavailable".to_owned(),
        };
        lines.push(format!("{label}\u{2003}{amount}"));
    }
    lines.push(format!(
        "\nMeasured total\u{2003}{:.1} MiB",
        total as f64 / 1024.
    ));
    lines.push(
        "\nShared pages count proportionally. Helper processes and GPU memory are excluded."
            .to_owned(),
    );
    lines.join("\n")
}
