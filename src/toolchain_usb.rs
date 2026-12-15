use crate::cli_prompts::{
    normalize_drive_root, prompt_line, save_tool_config, DeployTarget, PersistedToolConfig,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const GRADLE_ZIP_URL: &str = "https://services.gradle.org/distributions/gradle-9.5.1-bin.zip";
const PLATFORM_TOOLS_ZIP_URL: &str =
    "https://dl.google.com/android/repository/platform-tools-latest-windows.zip";
const JDK17_WIN_API_URL: &str =
    "https://api.adoptium.net/v3/assets/latest/17/hotspot?architecture=x64&image_type=jdk&os=windows&vendor=eclipse";
const CMDLINE_TOOLS_WIN_ZIP_URL: &str =
    "https://dl.google.com/android/repository/commandlinetools-win-11076708_latest.zip";
const LIGHT_SYSTEM_IMAGE: &str = "system-images;android-34;default;x86_64";

const DEFAULT_RULES_DB_JSON: &str = r#"{
  "version": 1,
  "tsx_tags": {
    "div": "Box",
    "section": "Box",
    "main": "Box",
    "nav": "Row",
    "header": "Row",
    "footer": "Row",
    "article": "Card",
    "aside": "Column",
    "p": "Text",
    "span": "Text",
    "h1": "Text",
    "h2": "Text",
    "h3": "Text",
    "button": "Button",
    "Link": "Button",
    "input": "TextField",
    "textarea": "TextField",
    "img": "Image"
  },
  "css_props": {
    "display:flex": "Row",
    "flex-direction:column": "Column",
    "width:100%": "Modifier.fillMaxWidth()",
    "padding": "Modifier.padding",
    "gap": "Spacer.height"
  },
  "tailwind_classes": {
    "w-full": "Modifier.fillMaxWidth()",
    "flex": "Row",
    "flex-row": "Row",
    "flex-col": "Column",
    "p-2": "padding=8",
    "p-4": "padding=16",
    "gap-2": "gap=8",
    "gap-4": "gap=16"
  }
}
"#;

fn detected_drives() -> Vec<String> {
    if cfg!(windows) {
        let mut drives = Vec::new();
        for ch in b'A'..=b'Z' {
            let letter = ch as char;
            let root = format!("{letter}:\\");
            if Path::new(&root).exists() {
                drives.push(format!("{letter}:"));
            }
        }
        drives
    } else {
        vec!["/".to_string()]
    }
}

fn auto_target_drive(cfg: &PersistedToolConfig) -> String {
    let drives = detected_drives();

    if !cfg.preferred_drive.trim().is_empty() {
        let norm = normalize_drive_root(&cfg.preferred_drive);
        let root = format!("{norm}\\");
        if Path::new(&root).exists() {
            let has_non_c = drives.iter().any(|d| !d.eq_ignore_ascii_case("C:"));
            if !norm.eq_ignore_ascii_case("C:") || !has_non_c {
                return norm;
            }
        }
    }

    if let Some(d) = drives.iter().find(|d| !d.eq_ignore_ascii_case("C:")) {
        return d.clone();
    }

    drives.into_iter().next().unwrap_or_else(|| "D:".to_string())
}

fn binary_works(bin: &str, test_args: &[&str]) -> bool {
    if bin.trim().is_empty() {
        return false;
    }
    if !bin.contains(":\\") && !bin.contains('/') && !Path::new(bin).exists() {
        return Command::new(bin)
            .args(test_args)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
    }
    Path::new(bin).is_file()
        && Command::new(bin)
            .args(test_args)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
}

fn is_jdk17_home(dir: &Path) -> bool {
    let java_bin = if cfg!(windows) {
        dir.join("bin").join("java.exe")
    } else {
        dir.join("bin").join("java")
    };
    if !java_bin.is_file() || !dir.join("lib").join("jvm.cfg").is_file() {
        return false;
    }
    let Ok(out) = Command::new(&java_bin).arg("-version").output() else {
        return false;
    };
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    combined.contains("version \"17") || combined.contains("17.")
}

fn collect_jdk_candidates(base: &Path, out: &mut Vec<PathBuf>) {
    if !base.is_dir() {
        return;
    }
    out.push(base.to_path_buf());
    if let Ok(entries) = fs::read_dir(base) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                out.push(p.clone());
                if let Ok(sub) = fs::read_dir(&p) {
                    for s in sub.flatten() {
                        if s.path().is_dir() {
                            out.push(s.path());
                        }
                    }
                }
            }
        }
    }
}

pub fn find_jdk17_home(cfg: &PersistedToolConfig) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if !cfg.java_home.trim().is_empty() {
        candidates.push(PathBuf::from(cfg.java_home.trim()));
    }
    if let Ok(env_jh) = std::env::var("JAVA_HOME") {
        if !env_jh.trim().is_empty() {
            candidates.push(PathBuf::from(env_jh.trim()));
        }
    }

    for drive in detected_drives() {
        let root = if cfg!(windows) {
            PathBuf::from(format!("{drive}\\"))
        } else {
            PathBuf::from(&drive)
        };
        collect_jdk_candidates(&root.join("AndroidToolchain"), &mut candidates);
        if cfg!(windows) {
            collect_jdk_candidates(&root.join("Program Files").join("Java"), &mut candidates);
            collect_jdk_candidates(
                &root.join("Program Files").join("Eclipse Adoptium"),
                &mut candidates,
            );
            collect_jdk_candidates(&root.join("Program Files").join("Microsoft"), &mut candidates);
            collect_jdk_candidates(
                &root.join("Program Files").join("Amazon Corretto"),
                &mut candidates,
            );
        }
    }

    candidates.into_iter().find(|p| is_jdk17_home(p))
}

fn is_valid_sdk_dir(dir: &Path) -> bool {
    dir.join("platforms").join("android-34").is_dir()
        && dir.join("platform-tools").is_dir()
        && dir.join("build-tools").is_dir()
}

pub fn find_android_sdk_dir(cfg: &PersistedToolConfig) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if !cfg.sdk_dir.trim().is_empty() {
        candidates.push(PathBuf::from(cfg.sdk_dir.trim()));
    }
    if let Ok(sdk) = std::env::var("ANDROID_HOME").or_else(|_| std::env::var("ANDROID_SDK_ROOT")) {
        if !sdk.trim().is_empty() {
            candidates.push(PathBuf::from(sdk.trim()));
        }
    }

    for drive in detected_drives() {
        let d_root = if cfg!(windows) {
            PathBuf::from(format!("{drive}\\"))
        } else {
            PathBuf::from(&drive)
        };
        candidates.push(d_root.join("AndroidToolchain").join("android-sdk"));
        candidates.push(d_root.join("AndroidToolchain"));
        candidates.push(d_root.join("Android").join("Sdk"));
        candidates.push(d_root.join("Android").join("android-sdk"));
    }

    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local_app).join("Android").join("Sdk"));
    }

    candidates
        .into_iter()
        .find(|p| is_valid_sdk_dir(p) || p.join("platforms").join("android-34").is_dir())
}

fn search_disk_for_file(roots: &[PathBuf], rel_suffix: &str) -> Option<String> {
    for root in roots {
        let candidate = root.join(rel_suffix);
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().to_string());
        }
    }
    None
}
pub fn find_adb_bin(cfg: &PersistedToolConfig) -> Option<String> {
    if !cfg.adb_bin.trim().is_empty() && binary_works(&cfg.adb_bin, &["version"]) {
        return Some(cfg.adb_bin.clone());
    }
    let mut roots = Vec::new();
    for drive in detected_drives() {
        let d_root = if cfg!(windows) {
            PathBuf::from(format!("{drive}\\"))
        } else {
            PathBuf::from(&drive)
        };
        roots.push(d_root.join("AndroidToolchain").join("android-sdk"));
        roots.push(d_root.join("AndroidToolchain"));
        roots.push(d_root.join("Android").join("Sdk"));
    }
    if !cfg.sdk_dir.is_empty() {
        roots.push(PathBuf::from(&cfg.sdk_dir));
    }
    if let Ok(sdk) = std::env::var("ANDROID_HOME").or_else(|_| std::env::var("ANDROID_SDK_ROOT")) {
        roots.push(PathBuf::from(sdk));
    }
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        roots.push(PathBuf::from(local_app).join("Android").join("Sdk"));
    }
    search_disk_for_file(
        &roots,
        if cfg!(windows) {
            "platform-tools/adb.exe"
        } else {
            "platform-tools/adb"
        },
    )
}

pub fn find_keytool_bin(cfg: &PersistedToolConfig) -> Option<String> {
    if let Some(jh) = find_jdk17_home(cfg) {
        let kt = jh.join(if cfg!(windows) {
            "bin/keytool.exe"
        } else {
            "bin/keytool"
        });
        if kt.is_file() {
            return Some(kt.to_string_lossy().to_string());
        }
    }
    if !cfg.keytool_bin.trim().is_empty() && Path::new(&cfg.keytool_bin).is_file() {
        return Some(cfg.keytool_bin.clone());
    }
    if let Ok(jh) = std::env::var("JAVA_HOME") {
        let kt = PathBuf::from(jh).join(if cfg!(windows) {
            "bin/keytool.exe"
        } else {
            "bin/keytool"
        });
        if kt.is_file() {
            return Some(kt.to_string_lossy().to_string());
        }
    }
    let fallback = if cfg!(windows) {
        "keytool.exe"
    } else {
        "keytool"
    };
    if binary_works(fallback, &["-help"]) {
        return Some(fallback.to_string());
    }
    None
}

fn parse_gradle_folder_version(name: &str) -> Option<(u32, u32, u32)> {
    let ver_str = name.strip_prefix("gradle-")?;
    let parts: Vec<u32> = ver_str
        .split('.')
        .take(3)
        .filter_map(|p| p.parse::<u32>().ok())
        .collect();
    if parts.is_empty() {
        return None;
    }
    Some((
        parts.first().copied().unwrap_or(0),
        parts.get(1).copied().unwrap_or(0),
        parts.get(2).copied().unwrap_or(0),
    ))
}

fn is_compatible_gradle_version(ver: (u32, u32, u32)) -> bool {
    if ver == (8, 7, 0) || ver >= (9, 6, 0) {
        return false;
    }
    ver >= (8, 14, 0)
}

pub fn find_gradle_bin(cfg: &PersistedToolConfig) -> Option<String> {
    if let Some(g) = newest_gradle(cfg) { return Some(g); }
    let cmd = if cfg!(windows) { "gradle.bat" } else { "gradle" };
    let is_blocked_path = |p: &str| {
        let low = p.to_ascii_lowercase().replace('\\', "/");
        low.contains("/gradle-8.7/") || low.contains("/gradle-9.6.0/")
    };

    if !cfg.gradle_bin.trim().is_empty()
        && !is_blocked_path(&cfg.gradle_bin)
        && binary_works(&cfg.gradle_bin, &["--version"])
    {
        return Some(cfg.gradle_bin.clone());
    }

    let mut candidates: Vec<((u32, u32, u32), String)> = Vec::new();
    for drive in detected_drives() {
        let toolchain_dir = if cfg!(windows) {
            PathBuf::from(format!("{drive}\\")).join("AndroidToolchain")
        } else {
            PathBuf::from(&drive).join("AndroidToolchain")
        };
        if let Ok(entries) = fs::read_dir(&toolchain_dir) {
            for entry in entries.flatten() {
                let file_name = entry.file_name().to_string_lossy().to_string();
                let Some(ver) = parse_gradle_folder_version(&file_name) else {
                    continue;
                };
                if !is_compatible_gradle_version(ver) {
                    continue;
                }
                let bin = entry.path().join("bin").join(cmd);
                let bin_str = bin.to_string_lossy().to_string();
                if bin.is_file() && binary_works(&bin_str, &["--version"]) {
                    candidates.push((ver, bin_str));
                }
            }
        }
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    if let Some((_, best_bin)) = candidates.into_iter().next() {
        return Some(best_bin);
    }

    if binary_works(cmd, &["--version"]) {
        return Some(cmd.to_string());
    }
    None
}


pub fn find_emulator_bin(cfg: &PersistedToolConfig) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        "emulator/emulator.exe"
    } else {
        "emulator/emulator"
    };
    let mut roots = Vec::new();
    if let Some(sdk) = find_android_sdk_dir(cfg) {
        roots.push(sdk);
    }
    if !cfg.sdk_dir.trim().is_empty() {
        roots.push(PathBuf::from(cfg.sdk_dir.trim()));
    }
    for drive in detected_drives() {
        let d_root = if cfg!(windows) {
            PathBuf::from(format!("{drive}\\"))
        } else {
            PathBuf::from(&drive)
        };
        roots.push(d_root.join("AndroidToolchain").join("android-sdk"));
        roots.push(d_root.join("Android").join("Sdk"));
    }
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        roots.push(PathBuf::from(local_app).join("Android").join("Sdk"));
    }
    search_disk_for_file(&roots, exe).map(PathBuf::from)
}

fn find_sdkmanager_bin(cfg: &PersistedToolConfig) -> Option<PathBuf> {
    let bat = if cfg!(windows) {
        "cmdline-tools/latest/bin/sdkmanager.bat"
    } else {
        "cmdline-tools/latest/bin/sdkmanager"
    };
    let mut roots = Vec::new();
    if let Some(sdk) = find_android_sdk_dir(cfg) {
        roots.push(sdk);
    }
    let drive = auto_target_drive(cfg);
    roots.push(
        PathBuf::from(format!("{drive}\\"))
            .join("AndroidToolchain")
            .join("android-sdk"),
    );
    search_disk_for_file(&roots, bat).map(PathBuf::from)
}

fn find_avdmanager_bin(cfg: &PersistedToolConfig) -> Option<PathBuf> {
    let bat = if cfg!(windows) {
        "cmdline-tools/latest/bin/avdmanager.bat"
    } else {
        "cmdline-tools/latest/bin/avdmanager"
    };
    let mut roots = Vec::new();
    if let Some(sdk) = find_android_sdk_dir(cfg) {
        roots.push(sdk);
    }
    let drive = auto_target_drive(cfg);
    roots.push(
        PathBuf::from(format!("{drive}\\"))
            .join("AndroidToolchain")
            .join("android-sdk"),
    );
    search_disk_for_file(&roots, bat).map(PathBuf::from)
}

pub fn ensure_tsx_rules_db(cfg: &PersistedToolConfig) -> PathBuf {
    let drive = auto_target_drive(cfg);
    let db_path = PathBuf::from(format!("{drive}\\"))
        .join("AndroidToolchain")
        .join("tsx_rules_db.json");
    if let Some(parent) = db_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    if !db_path.is_file() {
        let _ = fs::write(&db_path, DEFAULT_RULES_DB_JSON);
    }

    let url = cfg.rules_db_url.trim();
    if !url.is_empty() && cfg!(windows) {
        let tmp_path = db_path.with_extension("json.tmp");
        let ps_cmd = format!(
            "$ProgressPreference = 'SilentlyContinue'; \
             Invoke-WebRequest -Uri '{}' -OutFile '{}'",
            url.replace('\'', "''"),
            tmp_path.to_string_lossy().replace('\'', "''")
        );
        let ok = Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &ps_cmd,
            ])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok && tmp_path.is_file() {
            if let Ok(raw) = fs::read_to_string(&tmp_path) {
                if raw.contains("\"tsx_tags\"") && raw.contains("\"tailwind_classes\"") {
                    let existing_raw = fs::read_to_string(&db_path)
                        .unwrap_or_else(|_| DEFAULT_RULES_DB_JSON.to_string());
                    let mut merged_tags = parse_string_map_section(&existing_raw, "tsx_tags");
                    let mut merged_css = parse_string_map_section(&existing_raw, "css_props");
                    let mut merged_tw =
                        parse_string_map_section(&existing_raw, "tailwind_classes");

                    for (k, v) in parse_string_map_section(&raw, "tsx_tags") {
                        merged_tags.entry(k).or_insert(v);
                    }
                    for (k, v) in parse_string_map_section(&raw, "css_props") {
                        merged_css.entry(k).or_insert(v);
                    }
                    for (k, v) in parse_string_map_section(&raw, "tailwind_classes") {
                        merged_tw.entry(k).or_insert(v);
                    }

                    let merged_json =
                        serialize_rules_db_json(1, &merged_tags, &merged_css, &merged_tw);
                    let _ = fs::write(&db_path, merged_json);
                    println!(
                        "[INFO] Synced & merged TSX/CSS/Tailwind JSON database: {}",
                        db_path.display()
                    );
                }
            }
            let _ = fs::remove_file(&tmp_path);
        }
    }

    db_path
}

fn parse_string_map_section(json_text: &str, key: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let needle = format!("\"{key}\"");
    let Some(start_key) = json_text.find(&needle) else {
        return map;
    };
    let Some(brace_open_rel) = json_text[start_key..].find('{') else {
        return map;
    };
    let obj_start = start_key + brace_open_rel + 1;
    let Some(brace_close_rel) = json_text[obj_start..].find('}') else {
        return map;
    };
    let body = &json_text[obj_start..obj_start + brace_close_rel];

    for raw_line in body.lines() {
        let line = raw_line.trim().trim_end_matches(',');
        if line.is_empty() {
            continue;
        }
        if let Some((k_raw, v_raw)) = line.split_once(':') {
            let k = k_raw.trim().trim_matches('"').trim();
            let v = v_raw.trim().trim_matches('"').trim();
            if !k.is_empty() && !v.is_empty() {
                map.insert(k.to_string(), v.to_string());
            }
        }
    }
    map
}

fn serialize_rules_db_json(
    version: u32,
    tsx_tags: &BTreeMap<String, String>,
    css_props: &BTreeMap<String, String>,
    tailwind_classes: &BTreeMap<String, String>,
) -> String {
    fn dump_map(map: &BTreeMap<String, String>) -> String {
        let entries: Vec<String> = map
            .iter()
            .map(|(k, v)| {
                let ek = k.replace('\\', "\\\\").replace('"', "\\\"");
                let ev = v.replace('\\', "\\\\").replace('"', "\\\"");
                format!("    \"{ek}\": \"{ev}\"")
            })
            .collect();
        entries.join(",\n")
    }

    format!(
        "{{\n  \"version\": {version},\n  \"tsx_tags\": {{\n{}\n  }},\n  \"css_props\": {{\n{}\n  }},\n  \"tailwind_classes\": {{\n{}\n  }}\n}}\n",
        dump_map(tsx_tags),
        dump_map(css_props),
        dump_map(tailwind_classes)
    )
}

fn is_clean_rule_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 48
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))
}

pub fn record_learned_rules(
    cfg: &PersistedToolConfig,
    discovered_tags: &[String],
    discovered_classes: &[String],
) {
    let db_path = ensure_tsx_rules_db(cfg);
    let existing_text =
        fs::read_to_string(&db_path).unwrap_or_else(|_| DEFAULT_RULES_DB_JSON.to_string());

    let mut tsx_tags = parse_string_map_section(&existing_text, "tsx_tags");
    let mut css_props = parse_string_map_section(&existing_text, "css_props");
    let mut tailwind_classes = parse_string_map_section(&existing_text, "tailwind_classes");

    let mut added_count = 0usize;

    for raw_tag in discovered_tags {
        let tag = raw_tag.trim();
        if !is_clean_rule_token(tag) || tsx_tags.contains_key(tag) {
            continue;
        }
        let lower = tag.to_ascii_lowercase();
        let mapped = if lower.ends_with("icon") || lower.starts_with("icon") {
            "Icon"
        } else if lower.contains("btn") || lower.contains("button") || lower.contains("link") {
            "Button"
        } else if lower.contains("input") || lower.contains("field") {
            "TextField"
        } else if lower.contains("card") || lower.contains("tile") {
            "Card"
        } else if lower.contains("row") || lower.contains("bar") || lower.contains("nav") {
            "Row"
        } else {
            "Column"
        };
        tsx_tags.insert(tag.to_string(), mapped.to_string());
        added_count += 1;
    }

    for raw_cls in discovered_classes {
        let cls = raw_cls.trim();
        if !is_clean_rule_token(cls) {
            continue;
        }
        if cls.contains(':') && !cls.starts_with("p-") && !cls.starts_with("m-") {
            if !css_props.contains_key(cls) {
                css_props.insert(cls.to_string(), "Modifier".to_string());
                added_count += 1;
            }
        } else if !tailwind_classes.contains_key(cls) {
            let mapped = if cls == "w-full" {
                "Modifier.fillMaxWidth()"
            } else if cls == "flex" || cls == "flex-row" {
                "Row"
            } else if cls == "flex-col" {
                "Column"
            } else {
                "Modifier"
            };
            tailwind_classes.insert(cls.to_string(), mapped.to_string());
            added_count += 1;
        }
    }

    if added_count > 0 {
        let updated = serialize_rules_db_json(1, &tsx_tags, &css_props, &tailwind_classes);
        if fs::write(&db_path, updated).is_ok() {
            println!(
                "[INFO] Learned {added_count} new TSX/CSS/Tailwind rule(s) into {}",
                db_path.display()
            );
        }
    }
}

fn download_and_extract_zip(url: &str, zip_path: &Path, dest_dir: &Path) -> bool {
    let _ = fs::create_dir_all(dest_dir);
    if cfg!(windows) {
        let ps_cmd = format!(
            "$ProgressPreference = 'SilentlyContinue'; \
             Invoke-WebRequest -Uri '{}' -OutFile '{}'; \
             Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
            url.replace('\'', "''"),
            zip_path.to_string_lossy().replace('\'', "''"),
            zip_path.to_string_lossy().replace('\'', "''"),
            dest_dir.to_string_lossy().replace('\'', "''")
        );
        Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &ps_cmd,
            ])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    } else {
        let dl_ok = Command::new("curl")
            .args(["-fsSL", url, "-o", &zip_path.to_string_lossy()])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !dl_ok {
            return false;
        }
        Command::new("unzip")
            .args([
                "-qo",
                &zip_path.to_string_lossy(),
                "-d",
                &dest_dir.to_string_lossy(),
            ])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

fn download_and_extract_jdk17_win(zip_path: &Path, dest_dir: &Path) -> bool {
    let _ = fs::create_dir_all(dest_dir);
    let ps_cmd = format!(
        "$ProgressPreference = 'SilentlyContinue'; \
         $assets = Invoke-RestMethod -Uri '{}'; \
         $link = $assets[0].binary.package.link; \
         if (-not $link) {{ throw 'No JDK 17 package link found'; }} \
         Invoke-WebRequest -Uri $link -OutFile '{}'; \
         Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
        JDK17_WIN_API_URL.replace('\'', "''"),
        zip_path.to_string_lossy().replace('\'', "''"),
        zip_path.to_string_lossy().replace('\'', "''"),
        dest_dir.to_string_lossy().replace('\'', "''")
    );
    Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &ps_cmd,
        ])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn ensure_android_sdk_installed(cfg: &PersistedToolConfig, toolchain_root: &Path) -> Option<PathBuf> {
    if let Some(existing) = find_android_sdk_dir(cfg) {
        return Some(existing);
    }

    let sdk_root = toolchain_root.join("android-sdk");
    let downloads_dir = toolchain_root.join("_downloads");
    let cmdline_extract = sdk_root.join("cmdline-tools");
    let latest_dir = cmdline_extract.join("latest");

    if !latest_dir.join("bin").join("sdkmanager.bat").is_file() && cfg!(windows) {
        let zip_file = downloads_dir.join("commandlinetools-win.zip");
        println!(
            "Auto-updating Android SDK command-line tools in {}...",
            sdk_root.display()
        );
        if !download_and_extract_zip(CMDLINE_TOOLS_WIN_ZIP_URL, &zip_file, &cmdline_extract) {
            return None;
        }
        let extracted_inner = cmdline_extract.join("cmdline-tools");
        if extracted_inner.is_dir() && !latest_dir.exists() {
            let _ = fs::rename(&extracted_inner, &latest_dir);
        }
    }

    let sdkmanager = latest_dir.join("bin").join("sdkmanager.bat");
    if !sdkmanager.is_file() {
        return None;
    }

    println!("Installing Android SDK platform-tools, android-34, and build-tools;34.0.0...");
    let java_home_str = find_jdk17_home(cfg)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let status = Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &format!(
                "$env:JAVA_HOME = '{}'; \
                 (1..100 | ForEach-Object {{ 'y' }}) | & '{}' --sdk_root='{}' 'platform-tools' 'platforms;android-34' 'build-tools;34.0.0'",
                java_home_str.replace('\'', "''"),
                sdkmanager.to_string_lossy().replace('\'', "''"),
                sdk_root.to_string_lossy().replace('\'', "''")
            ),
        ])
        .status();

    if status.map(|s| s.success()).unwrap_or(false)
        || sdk_root.join("platforms").join("android-34").is_dir()
    {
        Some(sdk_root)
    } else {
        None
    }
}

pub fn ensure_tools_available(
    cfg: &mut PersistedToolConfig,
    need_gradle: bool,
    need_adb: bool,
    need_keytool: bool,
) -> bool {
    let target_drive = auto_target_drive(cfg);
    cfg.preferred_drive = target_drive.clone();
    let _ = ensure_tsx_rules_db(cfg);

    let toolchain_root = PathBuf::from(&target_drive).join("AndroidToolchain");
    let downloads_dir = toolchain_root.join("_downloads");
    let _ = fs::create_dir_all(&downloads_dir);

    if need_keytool && find_jdk17_home(cfg).is_none() && cfg!(windows) {
        let zip_file = downloads_dir.join("jdk17.zip");
        println!("Auto-updating JDK 17 on {target_drive}...");
        if download_and_extract_jdk17_win(&zip_file, &toolchain_root) {
            if let Some(jh) = find_jdk17_home(cfg) {
                cfg.java_home = jh.to_string_lossy().to_string();
                let kt = jh.join("bin/keytool.exe");
                if kt.is_file() {
                    cfg.keytool_bin = kt.to_string_lossy().to_string();
                }
            }
        }
    }

    if need_gradle && find_gradle_bin(cfg).is_none() {
        let zip_file = downloads_dir.join("gradle-9.5.1-bin.zip");
        println!("Auto-updating Gradle 9.5.1 on {target_drive}...");
        if download_and_extract_zip(GRADLE_ZIP_URL, &zip_file, &toolchain_root) {
            if let Some(g) = find_gradle_bin(cfg) {
                cfg.gradle_bin = g;
            }
        }
    }

    if need_gradle || need_adb {
        if let Some(sdk_path) = ensure_android_sdk_installed(cfg, &toolchain_root) {
            cfg.sdk_dir = sdk_path.to_string_lossy().to_string();
        }
    }

    if need_adb && find_adb_bin(cfg).is_none() {
        let zip_file = downloads_dir.join("platform-tools.zip");
        println!("Auto-updating Android platform-tools on {target_drive}...");
        if download_and_extract_zip(PLATFORM_TOOLS_ZIP_URL, &zip_file, &toolchain_root) {
            if let Some(a) = find_adb_bin(cfg) {
                cfg.adb_bin = a;
                if cfg.sdk_dir.is_empty() {
                    cfg.sdk_dir = toolchain_root.join("android-sdk").to_string_lossy().to_string();
                }
            }
        }
    }

    if let Some(g) = find_gradle_bin(cfg) {
        cfg.gradle_bin = g;
    }
    if let Some(a) = find_adb_bin(cfg) {
        cfg.adb_bin = a;
    }
    if let Some(jh) = find_jdk17_home(cfg) {
        cfg.java_home = jh.to_string_lossy().to_string();
        let kt = jh.join(if cfg!(windows) {
            "bin/keytool.exe"
        } else {
            "bin/keytool"
        });
        if kt.is_file() {
            cfg.keytool_bin = kt.to_string_lossy().to_string();
        }
    }

    save_tool_config(cfg);

    let ready_gradle = !need_gradle || find_gradle_bin(cfg).is_some();
    let ready_adb = !need_adb || find_adb_bin(cfg).is_some();
    let ready_jdk17 = !need_keytool || find_jdk17_home(cfg).is_some();
    ready_gradle && ready_adb && ready_jdk17
}

fn is_storage_full_message(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains("not enough space")
        || lower.contains("insufficient_storage")
        || lower.contains("enospc")
        || lower.contains("no space left on device")
}

fn has_authorized_usb_device(adb: &str) -> bool {
    Command::new(adb)
        .arg("devices")
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .skip(1)
                .any(|l| l.contains("\tdevice") && !l.starts_with("emulator-"))
        })
        .unwrap_or(false)
}

fn has_any_device(adb: &str) -> bool {
    Command::new(adb)
        .arg("devices")
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .skip(1)
                .any(|l| l.contains("\tdevice"))
        })
        .unwrap_or(false)
}

pub fn ensure_lightweight_emulator_ready(cfg: &mut PersistedToolConfig, adb: &str) -> bool {
    let drive = auto_target_drive(cfg);
    let toolchain_root = PathBuf::from(format!("{drive}\\")).join("AndroidToolchain");
    let sdk_root =
        find_android_sdk_dir(cfg).unwrap_or_else(|| toolchain_root.join("android-sdk"));
    let avd_home = toolchain_root.join(".android").join("avd");
    let _ = fs::create_dir_all(&avd_home);

    let java_home_str = find_jdk17_home(cfg)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    if find_emulator_bin(cfg).is_none()
        || !sdk_root
            .join("system-images")
            .join("android-34")
            .join("default")
            .is_dir()
    {
        if let Some(sdkmgr) = find_sdkmanager_bin(cfg) {
            println!("Installing ultra-light AOSP system image ({LIGHT_SYSTEM_IMAGE})...");
            let _ = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    &format!(
                        "$env:JAVA_HOME = '{}'; \
                         $env:ANDROID_SDK_ROOT = '{}'; \
                         $env:ANDROID_HOME = '{}'; \
                         (1..100 | ForEach-Object {{ 'y' }}) | & '{}' --sdk_root='{}' 'emulator' '{}'",
                        java_home_str.replace('\'', "''"),
                        sdk_root.to_string_lossy().replace('\'', "''"),
                        sdk_root.to_string_lossy().replace('\'', "''"),
                        sdkmgr.to_string_lossy().replace('\'', "''"),
                        sdk_root.to_string_lossy().replace('\'', "''"),
                        LIGHT_SYSTEM_IMAGE
                    ),
                ])
                .status();
        }
    }

    let Some(emu_bin) = find_emulator_bin(cfg) else {
        println!("[INFO] Android emulator binary not found.");
        return false;
    };

    let avd_name = "tsx_ultra_light_34";
    let avd_ini = avd_home.join(format!("{avd_name}.ini"));
    let avd_dir = avd_home.join(format!("{avd_name}.avd"));

    if !avd_ini.is_file() {
        if let Some(avd_mgr) = find_avdmanager_bin(cfg) {
            println!("Creating ultra-light AVD '{avd_name}'...");
            let _ = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    &format!(
                        "$env:JAVA_HOME = '{}'; \
                         $env:ANDROID_SDK_ROOT = '{}'; \
                         $env:ANDROID_HOME = '{}'; \
                         $env:ANDROID_AVD_HOME = '{}'; \
                         cmd /c 'echo no| \"{}\" create avd -n {} -k \"{}\" --device \"small_phone\" --force'",
                        java_home_str.replace('\'', "''"),
                        sdk_root.to_string_lossy().replace('\'', "''"),
                        sdk_root.to_string_lossy().replace('\'', "''"),
                        avd_home.to_string_lossy().replace('\'', "''"),
                        avd_mgr.to_string_lossy(),
                        avd_name,
                        LIGHT_SYSTEM_IMAGE
                    ),
                ])
                .status();
        }
    }

    let config_ini = avd_dir.join("config.ini");
    if config_ini.is_file() {
        if let Ok(mut text) = fs::read_to_string(&config_ini) {
            let overrides = [
                ("hw.ramSize", "1024"),
                ("vm.heapSize", "192"),
                ("hw.cpu.ncore", "2"),
                ("disk.dataPartition.size", "2G"),
                ("hw.audioInput", "no"),
                ("hw.audioOutput", "no"),
                ("hw.camera.back", "none"),
                ("hw.camera.front", "none"),
            ];
            for (key, val) in overrides {
                let prefix = format!("{key}=");
                if let Some(start) = text.find(&prefix) {
                    let line_end = text[start..]
                        .find('\n')
                        .map(|i| start + i)
                        .unwrap_or(text.len());
                    text.replace_range(start..line_end, &format!("{key}={val}"));
                } else {
                    text.push_str(&format!("\n{key}={val}"));
                }
            }
            let _ = fs::write(&config_ini, text);
        }
    }

    if !avd_ini.is_file() {
        println!("[INFO] Could not create ultra-light AVD '{avd_name}'.");
        return false;
    }

    cfg.avd_name = avd_name.to_string();
    save_tool_config(cfg);

    if !has_any_device(adb) {
        println!(
            "Launching ultra-light emulator '{avd_name}' (1024 MB RAM, 2 cores, no boot anim)..."
        );
        let _ = Command::new(&emu_bin)
            .env("ANDROID_SDK_ROOT", &sdk_root)
            .env("ANDROID_HOME", &sdk_root)
            .env("ANDROID_AVD_HOME", &avd_home)
            .args([
                "-avd",
                avd_name,
                "-memory",
                "1024",
                "-cores",
                "2",
                "-no-boot-anim",
                "-no-audio",
                "-no-snapshot-save",
                "-gpu",
                "angle_indirect",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }

    let _ = Command::new(adb).arg("wait-for-device").status();
    for _ in 0..45 {
        if let Ok(out) = Command::new(adb)
            .args(["shell", "getprop", "sys.boot_completed"])
            .output()
        {
            if String::from_utf8_lossy(&out.stdout).trim() == "1" {
                let _ = Command::new(adb)
                    .args([
                        "shell",
                        "settings",
                        "put",
                        "global",
                        "window_animation_scale",
                        "0",
                    ])
                    .status();
                let _ = Command::new(adb)
                    .args([
                        "shell",
                        "settings",
                        "put",
                        "global",
                        "transition_animation_scale",
                        "0",
                    ])
                    .status();
                let _ = Command::new(adb)
                    .args([
                        "shell",
                        "settings",
                        "put",
                        "global",
                        "animator_duration_scale",
                        "0",
                    ])
                    .status();
                return true;
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    has_any_device(adb)
}

pub fn run_live_debug_session(
    package_name: &str,
    apk_path: Option<&Path>,
    output_dir: &Path,
    cfg: &mut PersistedToolConfig,
    target: DeployTarget,
) {
    let build_apk_dir = output_dir.join("app").join("build").join("outputs").join("apk");
    let dist_dir = output_dir.join("dist");

    let Some(apk) = apk_path else {
        println!("[INFO] No newly copied APK path passed; check build directories if needed.");
        println!("Build APK folder: {}", build_apk_dir.display());
        println!("Dist folder:      {}", dist_dir.display());
        return;
    };

    let Some(adb) = find_adb_bin(cfg) else {
        println!("[INFO] `adb` not found; APK is ready in the build/dist folders.");
        println!("APK file:         {}", apk.display());
        println!("Build APK folder: {}", build_apk_dir.display());
        return;
    };

    match target {
        DeployTarget::Usb => {
            println!("\nChecking connected USB devices via adb...");
            let mut authorized = has_authorized_usb_device(&adb);
            if !authorized {
                if let Ok(out) = Command::new(&adb).arg("devices").output() {
                    let text = String::from_utf8_lossy(&out.stdout);
                    if text.lines().skip(1).any(|l| l.contains("\tunauthorized")) {
                        println!(
                            "Device is connected as `unauthorized`. Tap ALLOW on your phone screen, then press Enter..."
                        );
                        let _ = prompt_line("Press Enter once allowed", "");
                        authorized = has_authorized_usb_device(&adb);
                    }
                }
            }
            if !authorized {
                println!("[INFO] No authorized USB device found; APK remains in build/dist folders.");
                println!("APK file:         {}", apk.display());
                println!("Build APK folder: {}", build_apk_dir.display());
                return;
            }
        }
        DeployTarget::Emulator => {
            if !ensure_lightweight_emulator_ready(cfg, &adb) {
                println!("[INFO] Emulator not ready; APK remains in build/dist folders.");
                println!("APK file:         {}", apk.display());
                println!("Build APK folder: {}", build_apk_dir.display());
                return;
            }
        }
        DeployTarget::Auto => {
            if !has_authorized_usb_device(&adb) {
                let _ = ensure_lightweight_emulator_ready(cfg, &adb);
            }
        }
    }

    println!("Installing {}...", apk.display());
    let install_out = Command::new(&adb)
        .args(["install", "-r", &apk.to_string_lossy()])
        .output();

    match install_out {
        Ok(out) if out.status.success() => {}
        Ok(out) => {
            let combined = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            if is_storage_full_message(&combined) {
                println!(
                    "[INFO] Device storage is full — skipped install. APK is ready in build/dist folders:"
                );
                println!("APK file:         {}", apk.display());
                println!("Build APK folder: {}", build_apk_dir.display());
                return;
            }
            eprintln!("[FAILED] `adb install` failed.");
            eprintln!("APK file:         {}", apk.display());
            eprintln!("Build APK folder: {}", build_apk_dir.display());
            if !combined.trim().is_empty() {
                eprintln!("{combined}");
            }
            return;
        }
        Err(err) => {
            eprintln!("[FAILED] Could not run `adb install`: {err}");
            eprintln!("APK file:         {}", apk.display());
            eprintln!("Build APK folder: {}", build_apk_dir.display());
            return;
        }
    }

    let launch_target = format!("{package_name}/.MainActivity");
    println!("Launching {launch_target}...");
    let started = Command::new(&adb)
        .args(["shell", "am", "start", "-n", &launch_target])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    if !started {
        eprintln!("[FAILED] Could not start {launch_target}.");
        eprintln!("APK file:         {}", apk.display());
        eprintln!("Build APK folder: {}", build_apk_dir.display());
        return;
    }

    let mut pid: Option<String> = None;
    for _ in 0..6 {
        std::thread::sleep(Duration::from_millis(500));
        if let Ok(out) = Command::new(&adb)
            .args(["shell", "pidof", package_name])
            .output()
        {
            let found = String::from_utf8_lossy(&out.stdout)
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            if !found.is_empty() {
                pid = Some(found);
                break;
            }
        }
    }

    let Some(app_pid) = pid else {
        println!("[DONE] App launched, but process is not active for logcat.");
        println!("APK file:         {}", apk.display());
        println!("Build APK folder: {}", build_apk_dir.display());
        return;
    };

    println!("App running (PID {app_pid}). Streaming app logs only (Ctrl+C to stop)...");
    println!("APK file:         {}", apk.display());
    println!("Build APK folder: {}", build_apk_dir.display());
    let _ = Command::new(&adb)
        .args(["logcat", "-v", "time", "--pid", &app_pid])
        .status();
    println!("[DONE] Logcat session ended.");
    println!("APK file:         {}", apk.display());
    println!("Build APK folder: {}", build_apk_dir.display());
}

/// Newest Gradle already in AndroidToolchain (9.4 or later).
fn newest_gradle(cfg: &PersistedToolConfig) -> Option<String> {
    let drive = cfg.preferred_drive.trim().trim_end_matches('\\');
    let drive = if drive.is_empty() { "D:" } else { drive };
    let root = std::path::PathBuf::from(format!("{drive}\\")).join("AndroidToolchain");
    std::fs::read_dir(root)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let version = name.strip_prefix("gradle-")?.split('.')
                .map(|p| p.parse::<u32>().ok())
                .collect::<Option<Vec<_>>>()?;
            let bin = e.path().join("bin").join("gradle.bat");
            (version >= vec![9, 4] && bin.is_file()).then(|| (version, bin))
        })
        .max()
        .map(|(_, bin)| bin.to_string_lossy().into_owned())
}
