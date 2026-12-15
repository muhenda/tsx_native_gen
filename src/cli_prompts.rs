use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const TOOL_CONFIG_FILE: &str = "tsx_native_gen_tools.conf";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputMode {
    Project,
    Apk,
    Both,
}

impl OutputMode {
    pub fn from_input(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "2" | "apk" => OutputMode::Apk,
            "3" | "both" => OutputMode::Both,
            _ => OutputMode::Project,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeployTarget {
    Usb,
    Emulator,
    Auto,
}

impl DeployTarget {
    pub fn from_input(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "1" | "usb" | "device" => DeployTarget::Usb,
            "2" | "emu" | "emulator" => DeployTarget::Emulator,
            _ => DeployTarget::Auto,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeystoreSource {
    ExistingPc,
    ProjectKeystore,
    CreateNew,
}

impl KeystoreSource {
    pub fn from_input(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "1" | "pc" | "existing" => KeystoreSource::ExistingPc,
            "2" | "project" => KeystoreSource::ProjectKeystore,
            _ => KeystoreSource::CreateNew,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PersistedToolConfig {
    pub preferred_drive: String,
    pub gradle_bin: String,
    pub java_home: String,
    pub keytool_bin: String,
    pub adb_bin: String,
    pub sdk_dir: String,
    pub avd_name: String,
    pub rules_db_url: String,
}

#[derive(Debug, Clone)]
pub struct SigningConfig {
    pub enabled: bool,
    pub source: KeystoreSource,
    pub keystore_file: String,
    pub store_password: String,
    pub key_alias: String,
    pub key_password: String,
    pub dname: String,
}

#[derive(Debug, Clone)]
pub struct CompilerConfig {
    pub existing_project_dir: Option<PathBuf>,
    pub input_path: PathBuf,
    pub project_name: String,
    pub app_name: String,
    pub package_name: String,
    pub mode: OutputMode,
    pub signing: SigningConfig,
    pub live_usb: bool,
    pub deploy_target: DeployTarget,
}

pub fn prompt_line(label: &str, default_val: &str) -> String {
    print!("{label} [{default_val}]: ");
    let _ = io::stdout().flush();
    let mut buf = String::new();
    if io::stdin().read_line(&mut buf).is_ok() {
        let trimmed = buf.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    default_val.to_string()
}

pub fn prompt_yes_no(label: &str, default_yes: bool) -> bool {
    let hint = if default_yes { "Y/n" } else { "y/N" };
    let ans = prompt_line(
        &format!("{label} ({hint})"),
        if default_yes { "y" } else { "n" },
    );
    match ans.to_ascii_lowercase().as_str() {
        "y" | "yes" | "true" | "1" => true,
        "n" | "no" | "false" | "0" => false,
        _ => default_yes,
    }
}

pub fn normalize_drive_root(raw: &str) -> String {
    let trimmed = raw.trim();
    let drive_letter = trimmed
        .chars()
        .next()
        .filter(|c| c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or('D');
    format!("{drive_letter}:\\")
}

pub fn load_tool_config() -> PersistedToolConfig {
    let mut cfg = PersistedToolConfig {
        preferred_drive: "D:\\".to_string(),
        avd_name: "tsx_light_34".to_string(),
        ..Default::default()
    };
    if let Ok(content) = fs::read_to_string(TOOL_CONFIG_FILE) {
        for line in content.lines() {
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim();
                let val = v.trim();
                match key {
                    "preferred_drive" if !val.is_empty() => {
                        cfg.preferred_drive = normalize_drive_root(val);
                    }
                    "gradle_bin" => cfg.gradle_bin = val.to_string(),
                    "java_home" => cfg.java_home = val.to_string(),
                    "keytool_bin" => cfg.keytool_bin = val.to_string(),
                    "adb_bin" => cfg.adb_bin = val.to_string(),
                    "sdk_dir" => cfg.sdk_dir = val.to_string(),
                    "avd_name" if !val.is_empty() => cfg.avd_name = val.to_string(),
                    "rules_db_url" => cfg.rules_db_url = val.to_string(),
                    _ => {}
                }
            }
        }
    }
    cfg
}

pub fn save_tool_config(cfg: &PersistedToolConfig) {
    let data = format!(
        "preferred_drive={}\ngradle_bin={}\njava_home={}\nkeytool_bin={}\nadb_bin={}\nsdk_dir={}\navd_name={}\nrules_db_url={}\n",
        cfg.preferred_drive,
        cfg.gradle_bin,
        cfg.java_home,
        cfg.keytool_bin,
        cfg.adb_bin,
        cfg.sdk_dir,
        cfg.avd_name,
        cfg.rules_db_url
    );
    let _ = fs::write(TOOL_CONFIG_FILE, data);
}

pub fn sanitize_project_name(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_underscore = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_underscore = false;
        } else if !prev_underscore {
            out.push('_');
            prev_underscore = true;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "GeneratedComposeApp".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn sanitize_package_name(raw: &str) -> String {
    let segments: Vec<String> = raw
        .split('.')
        .map(|seg| {
            let mut clean: String = seg
                .trim()
                .to_ascii_lowercase()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if clean.is_empty() {
                clean = "app".to_string();
            } else if clean.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                clean = format!("p_{clean}");
            }
            clean
        })
        .filter(|s| !s.is_empty())
        .collect();
    if segments.len() < 2 {
        "com.example.generated".to_string()
    } else {
        segments.join(".")
    }
}

/// Ensures Certificate DN is valid X.500 format (e.g. "c" -> "CN=c, OU=Mobile, O=genz, C=UG").
pub fn normalize_dname(raw: &str, app_name: &str, project_name: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return format!("CN={}, OU=Mobile, O={}, C=UG", app_name, project_name);
    }
    if trimmed.contains('=') {
        return trimmed.to_string();
    }
    if trimmed.len() == 2 && trimmed.chars().all(|c| c.is_ascii_alphabetic()) {
        return format!(
            "CN={}, OU=Mobile, O={}, C={}",
            app_name,
            project_name,
            trimmed.to_ascii_uppercase()
        );
    }
    format!(
        "CN={}, OU=Mobile, O={}, C=UG",
        trimmed.replace(',', " "),
        project_name
    )
}

pub fn list_existing_projects(out_root: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(entries) = fs::read_dir(out_root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && p.join("app").join("build.gradle.kts").is_file() {
                dirs.push(p);
            }
        }
    }
    dirs.sort();
    dirs
}

fn read_package_from_gradle(project_dir: &Path) -> Option<String> {
    let gradle_file = project_dir.join("app").join("build.gradle.kts");
    let content = fs::read_to_string(gradle_file).ok()?;
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("applicationId = \"") {
            if let Some(pkg) = rest.strip_suffix('"') {
                return Some(pkg.to_string());
            }
        }
    }
    None
}

fn read_app_name_from_strings(project_dir: &Path) -> Option<String> {
    let strings_file = project_dir
        .join("app")
        .join("src")
        .join("main")
        .join("res")
        .join("values")
        .join("strings.xml");
    let content = fs::read_to_string(strings_file).ok()?;
    let start_tag = "<string name=\"app_name\">";
    let end_tag = "</string>";
    let s_idx = content.find(start_tag)? + start_tag.len();
    let e_idx = content[s_idx..].find(end_tag)? + s_idx;
    Some(content[s_idx..e_idx].trim().to_string())
}

fn prompt_signing_config(app_name: &str, project_name: &str) -> SigningConfig {
    let want_signing = prompt_yes_no("Sign release APK & export keystore into output folder?", true);
    if !want_signing {
        return SigningConfig {
            enabled: false,
            source: KeystoreSource::CreateNew,
            keystore_file: "release-key.jks".to_string(),
            store_password: String::new(),
            key_alias: "release_key".to_string(),
            key_password: String::new(),
            dname: String::new(),
        };
    }

    let src_choice = prompt_line(
        "Keystore option [1=existing on PC, 2=project keystore, 3=create new]",
        "3",
    );
    let source = KeystoreSource::from_input(&src_choice);

    let keystore_file = match source {
        KeystoreSource::ExistingPc => {
            prompt_line("Path to existing keystore (.jks/.keystore)", "release-key.jks")
        }
        KeystoreSource::ProjectKeystore => {
            prompt_line("Project keystore filename", "release-key.jks")
        }
        KeystoreSource::CreateNew => {
            prompt_line("New keystore filename", "release-key.jks")
        }
    };

    let key_alias = prompt_line("Key alias", "release_key");
    let store_password = loop {
        let p = prompt_line("Keystore password", "");
        if p.chars().count() >= 6 { break p; }
        println!("Password must be at least 6 characters.");
    };
    let key_password = loop {
        let p = prompt_line("Key password", &store_password);
        if p.chars().count() >= 6 { break p; }
        println!("Password must be at least 6 characters.");
    };
    let dname = if source == KeystoreSource::CreateNew {
        let raw_dname = prompt_line(
            "Certificate DN (CN=..., O=..., C=...)",
            &format!("CN={}, OU=Mobile, O={}, C=UG", app_name, project_name),
        );
        normalize_dname(&raw_dname, app_name, project_name)
    } else {
        String::new()
    };

    SigningConfig {
        enabled: true,
        source,
        keystore_file,
        store_password,
        key_alias,
        key_password,
        dname,
    }
}

fn prompt_deploy_target(active: bool) -> (bool, DeployTarget) {
    if !active {
        return (false, DeployTarget::Auto);
    }
    let run_live = prompt_yes_no("Run & live-debug app on device or emulator?", true);
    if !run_live {
        return (false, DeployTarget::Auto);
    }
    let choice = prompt_line(
        "Target [1=USB device, 2=lightweight emulator, 3=auto]",
        "3",
    );
    (true, DeployTarget::from_input(&choice))
}

pub fn parse_config_interactive() -> CompilerConfig {
    let mut args = std::env::args().skip(1).peekable();
    let mut input_arg: Option<PathBuf> = None;
    let mut cli_project: Option<String> = None;
    let mut cli_app: Option<String> = None;
    let mut cli_pkg: Option<String> = None;
    let mut cli_mode: Option<OutputMode> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--project-name" | "--project" => {
                if let Some(val) = args.next() {
                    cli_project = Some(val);
                }
            }
            "--app-name" | "--name" => {
                if let Some(val) = args.next() {
                    cli_app = Some(val);
                }
            }
            "--package" | "--pkg" => {
                if let Some(val) = args.next() {
                    cli_pkg = Some(val);
                }
            }
            "--mode" => {
                if let Some(val) = args.next() {
                    cli_mode = Some(OutputMode::from_input(&val));
                }
            }
            "--input" | "-i" => {
                if let Some(val) = args.next() {
                    input_arg = Some(PathBuf::from(val));
                }
            }
            other if !other.starts_with('-') && input_arg.is_none() => {
                input_arg = Some(PathBuf::from(other));
            }
            _ => {}
        }
    }

    let out_root = PathBuf::from("out");
    let existing = list_existing_projects(&out_root);

    if cli_project.is_none() && !existing.is_empty() {
        println!("\nExisting generated Android projects found in out\\:");
        println!("  [0] Create a NEW project from TSX");
        for (i, p) in existing.iter().enumerate() {
            let folder_name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("project");
            println!("  [{}] Continue with existing: {}", i + 1, folder_name);
        }
        let pick = prompt_line("Select option", "0");
        if let Ok(idx) = pick.trim().parse::<usize>() {
            if idx >= 1 && idx <= existing.len() {
                let chosen_dir = existing[idx - 1].clone();
                let project_name = chosen_dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(sanitize_project_name)
                    .unwrap_or_else(|| "GeneratedComposeApp".to_string());
                let app_name = read_app_name_from_strings(&chosen_dir)
                    .unwrap_or_else(|| project_name.replace('_', " "));
                let package_name = read_package_from_gradle(&chosen_dir)
                    .unwrap_or_else(|| "com.example.generated".to_string());

                let mode = match cli_mode {
                    Some(m) => m,
                    None => {
                        let choice = prompt_line(
                            "Action on existing project [1=keep source only, 2=build apk, 3=sign & build apk]",
                            "3",
                        );
                        OutputMode::from_input(&choice)
                    }
                };

                let signing = if mode == OutputMode::Both {
                    prompt_signing_config(&app_name, &project_name)
                } else {
                    SigningConfig {
                        enabled: false,
                        source: KeystoreSource::CreateNew,
                        keystore_file: "release-key.jks".to_string(),
                        store_password: String::new(),
                        key_alias: "release_key".to_string(),
                        key_password: String::new(),
                        dname: String::new(),
                    }
                };

                let (live_usb, deploy_target) = prompt_deploy_target(mode != OutputMode::Project);

                return CompilerConfig {
                    existing_project_dir: Some(chosen_dir),
                    input_path: PathBuf::from("tsx_app"),
                    project_name,
                    app_name,
                    package_name,
                    mode,
                    signing,
                    live_usb,
                    deploy_target,
                };
            }
        }
    }

    let input_path = match input_arg {
        Some(p) => p,
        None if Path::new("tsx_app").is_dir() => PathBuf::from("tsx_app"),
        None => PathBuf::from("sample.tsx"),
    };

    let project_name = match cli_project {
        Some(p) => sanitize_project_name(&p),
        None => sanitize_project_name(&prompt_line("Enter Project Name", "GeneratedComposeApp")),
    };

    let app_name = match cli_app {
        Some(a) => a.trim().to_string(),
        None => prompt_line("Enter App Name", &project_name.replace('_', " ")),
    };
    let app_name = if app_name.is_empty() {
        "Generated App".to_string()
    } else {
        app_name
    };

    let package_name = match cli_pkg {
        Some(pk) => sanitize_package_name(&pk),
        None => {
            let default_pkg = format!("com.example.{}", project_name.to_ascii_lowercase());
            sanitize_package_name(&prompt_line("Enter Package Name", &default_pkg))
        }
    };

    let mode = match cli_mode {
        Some(m) => m,
        None => {
            let choice = prompt_line(
                "Output type [1=project (source only), 2=apk, 3=both]",
                "1",
            );
            OutputMode::from_input(&choice)
        }
    };

    if mode == OutputMode::Project {
        return CompilerConfig {
            existing_project_dir: None,
            input_path,
            project_name,
            app_name,
            package_name,
            mode,
            signing: SigningConfig {
                enabled: false,
                source: KeystoreSource::CreateNew,
                keystore_file: "release-key.jks".to_string(),
                store_password: String::new(),
                key_alias: "release_key".to_string(),
                key_password: String::new(),
                dname: String::new(),
            },
            live_usb: false,
            deploy_target: DeployTarget::Auto,
        };
    }

    let signing = prompt_signing_config(&app_name, &project_name);
    let (live_usb, deploy_target) = prompt_deploy_target(true);

    CompilerConfig {
        existing_project_dir: None,
        input_path,
        project_name,
        app_name,
        package_name,
        mode,
        signing,
        live_usb,
        deploy_target,
    }
}
