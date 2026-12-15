use std::collections::HashSet;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

const SCRIPT: &str = include_str!("gen_icons.mjs");
static ICONS: OnceLock<HashSet<String>> = OnceLock::new();

/// Call once, before any screen is generated.
pub fn generate(input: &Path, project_dir: &Path, cache_dir: &Path) {
    let script = cache_dir.join("gen_icons.mjs");
    if std::fs::create_dir_all(cache_dir).and_then(|_| std::fs::write(&script, SCRIPT)).is_err() {
        eprintln!("[WARN] Could not write the icon script to {}", cache_dir.display());
        return;
    }
    let java_dir = project_dir.join("app").join("src").join("main").join("java");
    let result = Command::new("node")
        .arg(&script)
        .arg(input)
        .arg(&java_dir)
        .arg(cache_dir)
        .stderr(Stdio::inherit())
        .output();
    match result {
        Ok(out) if out.status.success() => {
            let names: HashSet<String> = String::from_utf8_lossy(&out.stdout)
                .split_whitespace()
                .map(str::to_string)
                .collect();
            println!("[INFO] Generated {} icon(s)", names.len());
            let _ = ICONS.set(names);
        }
        _ => eprintln!("[WARN] Icon generation failed (is Node.js installed?)"),
    }
}

pub fn has(tag: &str) -> bool {
    ICONS.get().is_some_and(|set| set.contains(tag))
}
