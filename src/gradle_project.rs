use crate::cli_prompts::{prompt_line, CompilerConfig, PersistedToolConfig};
use crate::codegen_compose::escape_kotlin_string;
use crate::toolchain_usb::{find_android_sdk_dir, find_gradle_bin, find_jdk17_home};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const FALLBACK_GOOGLE_SERVICES_VERSION: &str = "4.4.2";
const FALLBACK_FIREBASE_BOM_VERSION: &str = "35.2.0";
const FALLBACK_AGP_VERSION: &str = "8.5.0";
const FALLBACK_KOTLIN_VERSION: &str = "2.0.0";
const FALLBACK_ACTIVITY_COMPOSE_VERSION: &str = "1.9.0";
const FALLBACK_COMPOSE_BOM_VERSION: &str = "2024.06.00";

#[derive(Debug, Clone, Default)]
pub struct DetectedFirebaseServices {
    pub auth: bool,
    pub firestore: bool,
    pub database: bool,
    pub storage: bool,
    pub messaging: bool,
    pub analytics: bool,
}

impl DetectedFirebaseServices {
    pub fn any(&self) -> bool {
        self.auth
            || self.firestore
            || self.database
            || self.storage
            || self.messaging
            || self.analytics
    }
}

fn escape_xml_string(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn versions_cache_path(cfg: &PersistedToolConfig) -> PathBuf {
    let drive = if cfg.preferred_drive.trim().is_empty() {
        "D:".to_string()
    } else {
        cfg.preferred_drive.trim().trim_end_matches('\\').to_string()
    };
    PathBuf::from(format!("{drive}\\"))
        .join("AndroidToolchain")
        .join("versions_cache.json")
}

fn load_version_cache(cache_file: &Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Ok(text) = fs::read_to_string(cache_file) else {
        return map;
    };
    for line in text.lines() {
        let trimmed = line.trim().trim_end_matches(',');
        if !trimmed.starts_with('"') {
            continue;
        }
        if let Some((k_raw, v_raw)) = trimmed.split_once(':') {
            let k = k_raw.trim().trim_matches('"').trim();
            let v = v_raw.trim().trim_matches('"').trim();
            if !k.is_empty() && !v.is_empty() {
                map.insert(k.to_string(), v.to_string());
            }
        }
    }
    map
}

fn save_version_cache(cache_file: &Path, map: &BTreeMap<String, String>) {
    if let Some(parent) = cache_file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let entries: Vec<String> = map
        .iter()
        .map(|(k, v)| {
            let ek = k.replace('\\', "\\\\").replace('"', "\\\"");
            let ev = v.replace('\\', "\\\\").replace('"', "\\\"");
            format!("  \"{ek}\": \"{ev}\"")
        })
        .collect();
    let body = format!("{{\n{}\n}}\n", entries.join(",\n"));
    let _ = fs::write(cache_file, body);
}

fn extract_xml_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].trim())
}

fn is_stable_version(v: &str) -> bool {
    let lower = v.to_ascii_lowercase();
    !v.is_empty()
        && !lower.contains("alpha")
        && !lower.contains("beta")
        && !lower.contains("rc")
        && !lower.contains("snapshot")
        && !lower.contains("dev")
        && !lower.contains("m1")
        && !lower.contains("m2")
}



fn fetch_text_url(url: &str) -> Option<String> {
    if cfg!(windows) {
        let ps_cmd = format!(
            "$ProgressPreference = 'SilentlyContinue'; \
             try {{ (Invoke-WebRequest -Uri '{}' -UseBasicParsing -TimeoutSec 6).Content }} catch {{ '' }}",
            url.replace('\'', "''")
        );
        let out = Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &ps_cmd,
            ])
            .output()
            .ok()?;
        if out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !txt.is_empty() {
                return Some(txt);
            }
        }
        None
    } else {
        let out = Command::new("curl")
            .args(["-fsSL", "--max-time", "6", url])
            .output()
            .ok()?;
        if out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !txt.is_empty() {
                return Some(txt);
            }
        }
        None
    }
}

fn parse_latest_stable_with_prefix(xml: &str, prefix: Option<&str>) -> Option<String> {
    extract_xml_tag(xml, "versions")?
        .split("<version>")
        .filter_map(|part| part.split_once("</version>").map(|(v, _)| v.trim()))
        .filter(|v| is_stable_version(v) && prefix.is_none_or(|p| v.starts_with(p)))
        .max_by_key(|v| parse_semver_tuple(v))
        .map(str::to_string)
}

fn resolve_artifact_version(
    cfg: &PersistedToolConfig,
    group: &str,
    artifact: &str,
    fallback: &str,
) -> String {
    let key = format!("{group}:{artifact}");
    let required_prefix = if group == "com.android.tools.build" && artifact == "gradle" {
        Some("8.")
    } else {
        None
    };

    let cache_file = versions_cache_path(cfg);
    let mut cache = load_version_cache(&cache_file);

    let group_path = group.replace('.', "/");
    let urls = [
        format!("https://dl.google.com/dl/android/maven2/{group_path}/{artifact}/maven-metadata.xml"),
        format!("https://repo1.maven.org/maven2/{group_path}/{artifact}/maven-metadata.xml"),
    ];

    for url in urls {
        if let Some(xml) = fetch_text_url(&url) {
            if let Some(ver) = parse_latest_stable_with_prefix(&xml, required_prefix) {
                cache.insert(key, ver.clone());
                save_version_cache(&cache_file, &cache);
                return ver;
            }
        }
    }

    if let Some(cached) = cache.get(&key) {
        let trimmed = cached.trim();
        if !trimmed.is_empty() && required_prefix.is_none_or(|p| trimmed.starts_with(p)) {
            return trimmed.to_string();
        }
    }

    fallback.to_string()
}

pub fn ensure_project_names(
    app_name: &mut String,
    project_name: &mut String,
    package_name: &mut String,
) {
    if app_name.trim().is_empty() {
        let entered = prompt_line("Missing app name. Enter an app name", "MyApp");
        *app_name = if entered.trim().is_empty() {
            "MyApp".to_string()
        } else {
            entered.trim().to_string()
        };
    }

    if project_name.trim().is_empty() {
        let fallback: String = app_name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let entered = prompt_line("Missing project folder name. Enter project name", &fallback);
        *project_name = if entered.trim().is_empty() {
            fallback
        } else {
            entered.trim().to_string()
        };
    }

    if package_name.trim().is_empty() {
        let clean_slug: String = project_name
            .to_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        let default_pkg = if clean_slug.is_empty() {
            "com.example.app".to_string()
        } else {
            format!("com.example.{clean_slug}")
        };
        let entered = prompt_line("Missing package name. Enter Android package name", &default_pkg);
        *package_name = if entered.trim().is_empty() {
            default_pkg
        } else {
            entered.trim().to_string()
        };
    }
}

fn scan_text_for_firebase(text: &str, svc: &mut DetectedFirebaseServices) {
    let lower = text.to_ascii_lowercase();
    if lower.contains("firebase/auth")
        || lower.contains("getauth")
        || lower.contains("signinwith")
        || lower.contains("createuserwith")
        || lower.contains("firebaseauth")
    {
        svc.auth = true;
    }
    if lower.contains("firebase/firestore")
        || lower.contains("getfirestore")
        || lower.contains("adddoc")
        || lower.contains("setdoc")
        || lower.contains("getdocs")
        || lower.contains("firebasefirestore")
    {
        svc.firestore = true;
    }
    if lower.contains("firebase/database")
        || lower.contains("getdatabase")
        || lower.contains("firebasedatabase")
    {
        svc.database = true;
    }
    if lower.contains("firebase/storage")
        || lower.contains("getstorage")
        || lower.contains("firebasestorage")
    {
        svc.storage = true;
    }
    if lower.contains("firebase/messaging")
        || lower.contains("getmessaging")
        || lower.contains("firebasemessaging")
    {
        svc.messaging = true;
    }
    if lower.contains("firebase/analytics")
        || lower.contains("getanalytics")
        || lower.contains("firebaseanalytics")
    {
        svc.analytics = true;
    }
    if lower.contains("firebase") && !svc.any() {
        svc.analytics = true;
    }
}

pub fn detect_firebase_services(project_dir: &Path, input_path: &Path) -> DetectedFirebaseServices {
    let mut svc = DetectedFirebaseServices::default();

    fn walk_scan(dir: &Path, exts: &[&str], svc: &mut DetectedFirebaseServices) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if matches!(
                    name,
                    "node_modules" | ".next" | ".git" | "build" | "dist" | ".gradle"
                ) {
                    continue;
                }
                walk_scan(&p, exts, svc);
            } else if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                if exts.contains(&ext) {
                    if let Ok(content) = fs::read_to_string(&p) {
                        scan_text_for_firebase(&content, svc);
                    }
                }
            }
        }
    }

    if input_path.is_file() {
        if let Ok(content) = fs::read_to_string(input_path) {
            scan_text_for_firebase(&content, &mut svc);
        }
    } else if input_path.is_dir() {
        walk_scan(input_path, &["tsx", "ts", "jsx", "js"], &mut svc);
    }

    let java_dir = project_dir.join("app").join("src").join("main").join("java");
    if java_dir.is_dir() {
        walk_scan(&java_dir, &["kt"], &mut svc);
    }

    svc
}

fn build_firebase_dependencies_block(
    svc: &DetectedFirebaseServices,
    firebase_bom_version: &str,
) -> String {
    if !svc.any() {
        return String::new();
    }
    let mut lines = vec![format!(
        "    implementation(platform(\"com.google.firebase:firebase-bom:{firebase_bom_version}\"))"
    )];
    if svc.auth {
        lines.push("    implementation(\"com.google.firebase:firebase-auth\")".to_string());
    }
    if svc.firestore {
        lines.push("    implementation(\"com.google.firebase:firebase-firestore\")".to_string());
    }
    if svc.database {
        lines.push("    implementation(\"com.google.firebase:firebase-database\")".to_string());
    }
    if svc.storage {
        lines.push("    implementation(\"com.google.firebase:firebase-storage\")".to_string());
    }
    if svc.messaging {
        lines.push("    implementation(\"com.google.firebase:firebase-messaging\")".to_string());
    }
    if svc.analytics {
        lines.push("    implementation(\"com.google.firebase:firebase-analytics\")".to_string());
    }
    format!("\n{}\n", lines.join("\n"))
}

fn collect_referenced_drawables(src_root: &Path) -> Vec<String> {
    let mut names = BTreeSet::new();
    names.insert("logo".to_string());

    fn walk(dir: &Path, names: &mut BTreeSet<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, names);
            } else if path.extension().and_then(|e| e.to_str()) == Some("kt") {
                if let Ok(content) = fs::read_to_string(&path) {
                    let marker = "R.drawable.";
                    let mut idx = 0;
                    while let Some(pos) = content[idx..].find(marker) {
                        let start = idx + pos + marker.len();
                        let ident: String = content[start..]
                            .chars()
                            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                            .collect();
                        if !ident.is_empty() {
                            names.insert(ident);
                        }
                        idx = start;
                    }
                }
            }
        }
    }

    if src_root.is_dir() {
        walk(src_root, &mut names);
    }
    names.into_iter().collect()
}

pub fn ensure_missing_drawables(project_dir: &Path) {
    let main_dir = project_dir.join("app").join("src").join("main");
    let drawable_dir = main_dir.join("res").join("drawable");
    let _ = fs::create_dir_all(&drawable_dir);

    let refs = collect_referenced_drawables(&main_dir.join("java"));
    let mut created: Vec<String> = Vec::new();

    for name in refs {
        let xml_path = drawable_dir.join(format!("{name}.xml"));
        let png_path = drawable_dir.join(format!("{name}.png"));
        let jpg_path = drawable_dir.join(format!("{name}.jpg"));
        let webp_path = drawable_dir.join(format!("{name}.webp"));

        if xml_path.exists() || png_path.exists() || jpg_path.exists() || webp_path.exists() {
            continue;
        }

        let vector_xml = if name == "logo" {
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
             <vector xmlns:android=\"http://schemas.android.com/apk/res/android\"\n\
                 android:width=\"96dp\"\n\
                 android:height=\"96dp\"\n\
                 android:viewportWidth=\"96\"\n\
                 android:viewportHeight=\"96\">\n\
                 <path\n\
                     android:fillColor=\"#FF3B82F6\"\n\
                     android:pathData=\"M48,8 A40,40 0 1,0 48,88 A40,40 0 1,0 48,8 Z\" />\n\
                 <path\n\
                     android:fillColor=\"#FFFFFFFF\"\n\
                     android:pathData=\"M34,52 L44,62 L64,36 L58,31 L44,50 L39,45 Z\" />\n\
             </vector>\n"
        } else {
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
             <vector xmlns:android=\"http://schemas.android.com/apk/res/android\"\n\
                 android:width=\"120dp\"\n\
                 android:height=\"120dp\"\n\
                 android:viewportWidth=\"120\"\n\
                 android:viewportHeight=\"120\">\n\
                 <path\n\
                     android:fillColor=\"#FFE2E8F0\"\n\
                     android:pathData=\"M8,8 H112 V112 H8 Z\" />\n\
                 <path\n\
                     android:fillColor=\"#FF64748B\"\n\
                     android:pathData=\"M24,84 L48,54 L66,74 L80,58 L96,84 Z\" />\n\
                 <path\n\
                     android:fillColor=\"#FF94A3B8\"\n\
                     android:pathData=\"M42,36 A10,10 0 1,0 42,56 A10,10 0 1,0 42,36 Z\" />\n\
             </vector>\n"
        };

        if fs::write(&xml_path, vector_xml).is_ok() {
            created.push(format!("res/drawable/{name}.xml"));
        }
    }

    if !created.is_empty() {
        println!(
            "[INFO] Auto-created placeholder image(s): {} — you can replace these with your own logos/images and rebuild anytime.",
            created.join(", ")
        );
    }
}

pub fn write_android_studio_skeleton(
    project_dir: &Path,
    config: &CompilerConfig,
    cfg: &PersistedToolConfig,
) {
    let mut app_name = config.app_name.clone();
    let mut project_name = config.project_name.clone();
    let mut package_name = config.package_name.clone();
    ensure_project_names(&mut app_name, &mut project_name, &mut package_name);

    let escaped_app_name = escape_xml_string(&app_name);
    let firebase_svc = detect_firebase_services(project_dir, &config.input_path);
    let has_firebase = firebase_svc.any();

    println!("[INFO] Checking latest library & plugin versions dynamically...");
    let resolved_agp_version = resolve_artifact_version(
        cfg,
        "com.android.tools.build",
        "gradle",
        FALLBACK_AGP_VERSION,
    );
    let agp_version = ensure_min_agp_version(&resolved_agp_version, "9.1.0");
    let kotlin_version = resolve_artifact_version(
        cfg,
        "org.jetbrains.kotlin",
        "kotlin-gradle-plugin",
        FALLBACK_KOTLIN_VERSION,
    );
    let activity_compose_version = resolve_artifact_version(
        cfg,
        "androidx.activity",
        "activity-compose",
        FALLBACK_ACTIVITY_COMPOSE_VERSION,
    );
    let compose_bom_version = resolve_artifact_version(
        cfg,
        "androidx.compose",
        "compose-bom",
        FALLBACK_COMPOSE_BOM_VERSION,
    );
    let gms_plugin_version = if has_firebase {
        resolve_artifact_version(
            cfg,
            "com.google.gms",
            "google-services",
            FALLBACK_GOOGLE_SERVICES_VERSION,
        )
    } else {
        FALLBACK_GOOGLE_SERVICES_VERSION.to_string()
    };
    let firebase_bom_version = if has_firebase {
        resolve_artifact_version(
            cfg,
            "com.google.firebase",
            "firebase-bom",
            FALLBACK_FIREBASE_BOM_VERSION,
        )
    } else {
        FALLBACK_FIREBASE_BOM_VERSION.to_string()
    };

    if has_firebase {
        let gs_path = project_dir.join("app").join("google-services.json");
        if !gs_path.is_file() {
            println!(
                "[INFO] Firebase detected — drop your google-services.json into {} before running Gradle.",
                gs_path.display()
            );
        }
    }

    let _ = fs::create_dir_all(project_dir.join("gradle").join("wrapper"));
    let _ = fs::create_dir_all(
        project_dir
            .join("app")
            .join("src")
            .join("main")
            .join("res")
            .join("values"),
    );
    for density in ["mdpi", "hdpi", "xhdpi", "xxhdpi", "xxxhdpi"] {
        let _ = fs::create_dir_all(
            project_dir
                .join("app")
                .join("src")
                .join("main")
                .join("res")
                .join(format!("mipmap-{density}")),
        );
    }
    ensure_missing_drawables(project_dir);

    let _ = fs::write(
        project_dir.join(".gitignore"),
        "*.iml\n.gradle\n/local.properties\n/.idea\n.DS_Store\n/build\n/app/build\n/captures\n.externalNativeBuild\n.cxx\n",
    );

    let _ = fs::write(
        project_dir.join("gradle.properties"),
        "org.gradle.jvmargs=-Xmx1536m -Xms256m -XX:MaxMetaspaceSize=768m -Dfile.encoding=UTF-8\norg.gradle.caching=true\norg.gradle.configureondemand=true\norg.gradle.workers.max=1\nandroid.useAndroidX=true\nandroid.nonTransitiveRClass=true\nkotlin.code.style=official\nkotlin.compiler.execution.strategy=in-process\n",
    );

    let _ = fs::write(
        project_dir
            .join("gradle")
            .join("wrapper")
            .join("gradle-wrapper.properties"),
        "distributionBase=GRADLE_USER_HOME\ndistributionPath=wrapper/dists\ndistributionUrl=https\\://services.gradle.org/distributions/gradle-9.6.0-bin.zip\nzipStoreBase=GRADLE_USER_HOME\nzipStorePath=wrapper/dists\n",
    );

    let sdk_candidate = find_android_sdk_dir(cfg).or_else(|| {
        if !cfg.sdk_dir.trim().is_empty() {
            Some(PathBuf::from(cfg.sdk_dir.trim()))
        } else {
            std::env::var("ANDROID_HOME")
                .or_else(|_| std::env::var("ANDROID_SDK_ROOT"))
                .ok()
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from)
        }
    });
    if let Some(sdk_dir) = sdk_candidate {
        let escaped_sdk = sdk_dir
            .to_string_lossy()
            .replace('\\', "\\\\")
            .replace(':', "\\:");
        let _ = fs::write(
            project_dir.join("local.properties"),
            format!("sdk.dir={escaped_sdk}\n"),
        );
    }

    let _ = fs::write(
        project_dir.join("settings.gradle.kts"),
        format!(
            "pluginManagement {{\n\
                 repositories {{\n\
                     google()\n\
                     mavenCentral()\n\
                     gradlePluginPortal()\n\
                 }}\n\
             }}\n\
             dependencyResolutionManagement {{\n\
                 repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)\n\
                 repositories {{\n\
                     google()\n\
                     mavenCentral()\n\
                 }}\n\
             }}\n\
             rootProject.name = \"{}\"\n\
             include(\":app\")\n",
            project_name
        ),
    );

    let gms_plugin_version = ensure_min_agp_version(&gms_plugin_version, FALLBACK_GOOGLE_SERVICES_VERSION);
    let root_gms_plugin = if has_firebase {
        format!(
            "    id(\"com.google.gms.google-services\") version \"{gms_plugin_version}\" apply false\n"
        )
    } else {
        String::new()
    };

    let _ = fs::write(
        project_dir.join("build.gradle.kts"),
        format!(
            "plugins {{\n\
                 id(\"com.android.application\") version \"{agp_version}\" apply false\n\
                 id(\"org.jetbrains.kotlin.plugin.compose\") version \"{kotlin_version}\" apply false\n\
             {root_gms_plugin}}}\n"
        ),
    );

    let _ = fs::write(
        project_dir.join("app").join("proguard-rules.pro"),
        format!(
            "# Keep generated Compose screens and navigation classes\n-keep class {}.** {{ *; }}\n",
            package_name
        ),
    );

    let ks_file_name = Path::new(&config.signing.keystore_file)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("release-key.jks");

    let signing_block = if config.signing.enabled {
        let ks_rel = format!("../signing/{ks_file_name}");
        format!(
            "    signingConfigs {{\n\
                 create(\"release\") {{\n\
                     storeFile = file(\"{ks_rel}\")\n\
                     storePassword = \"{}\"\n\
                     keyAlias = \"{}\"\n\
                     keyPassword = \"{}\"\n\
                 }}\n\
             }}\n\n",
            escape_kotlin_string(&config.signing.store_password),
            escape_kotlin_string(&config.signing.key_alias),
            escape_kotlin_string(&config.signing.key_password),
        )
    } else {
        String::new()
    };

    let release_signing_ref = if config.signing.enabled {
        "                signingConfig = signingConfigs.getByName(\"release\")\n"
    } else {
        ""
    };

    let app_gms_plugin = if has_firebase {
        "    id(\"com.google.gms.google-services\")\n"
    } else {
        ""
    };
    let firebase_deps_block = build_firebase_dependencies_block(&firebase_svc, &firebase_bom_version);

    let _ = fs::write(
        project_dir.join("app").join("build.gradle.kts"),
        format!(
            "plugins {{\n\
                 id(\"com.android.application\")\n\
                 id(\"org.jetbrains.kotlin.plugin.compose\")\n\
             {app_gms_plugin}}}\n\n\
             android {{\n\
                 namespace = \"{}\"\n\
                 compileSdk {{ version = release(37) {{ minorApiLevel = 0 }} }}\n\n\
                 defaultConfig {{\n\
                     applicationId = \"{}\"\n\
                     minSdk = 24\n\
                     targetSdk = 36\n\
                     versionCode = 1\n\
                     versionName = \"1.0\"\n\
                 }}\n\n\
             {signing_block}    buildTypes {{\n\
                     release {{\n\
                         isMinifyEnabled = true\n\
                         isShrinkResources = true\n\
             {release_signing_ref}            proguardFiles(\n\
                             getDefaultProguardFile(\"proguard-android-optimize.txt\"),\n\
                             \"proguard-rules.pro\"\n\
                         )\n\
                     }}\n\
                 }}\n\n\
                 lint {{ checkReleaseBuilds = false }}\n\
                 compileOptions {{\n\
                     sourceCompatibility = JavaVersion.VERSION_17\n\
                     targetCompatibility = JavaVersion.VERSION_17\n\
                 }}\n\
                 buildFeatures {{\n\
                     compose = true\n\
                 }}\n\
             }}\n\n\
             kotlin {{\n\
                 compilerOptions {{\n\
                     jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)\n\
                 }}\n\
             }}\n\n\
             dependencies {{\n\
                 implementation(\"androidx.activity:activity-compose:{activity_compose_version}\")\n\
                 implementation(platform(\"androidx.compose:compose-bom:{compose_bom_version}\"))\n\
                 implementation(\"androidx.compose.ui:ui\")\n\
                 implementation(\"androidx.compose.material3:material3\")\n\
             {firebase_deps_block}}}\n",
            package_name, package_name
        ),
    );

    let _ = fs::write(
        project_dir
            .join("app")
            .join("src")
            .join("main")
            .join("res")
            .join("values")
            .join("strings.xml"),
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources>\n    <string name=\"app_name\">{escaped_app_name}</string>\n</resources>\n"
        ),
    );

    let _ = fs::write(
        project_dir
            .join("app")
            .join("src")
            .join("main")
            .join("res")
            .join("values")
            .join("themes.xml"),
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources>\n    <style name=\"Theme.GeneratedApp\" parent=\"android:Theme.Material.Light.NoActionBar\" />\n</resources>\n",
    );

    let _ = fs::write(
        project_dir
            .join("app")
            .join("src")
            .join("main")
            .join("AndroidManifest.xml"),
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <manifest xmlns:android=\"http://schemas.android.com/apk/res/android\">\n\
             <application\n\
                 android:label=\"@string/app_name\"\n\
                 android:theme=\"@style/Theme.GeneratedApp\">\n\
                 <activity\n\
                     android:name=\".MainActivity\"\n\
                     android:exported=\"true\">\n\
                     <intent-filter>\n\
                         <action android:name=\"android.intent.action.MAIN\" />\n\
                         <category android:name=\"android.intent.category.LAUNCHER\" />\n\
                     </intent-filter>\n\
                 </activity>\n\
             </application>\n\
         </manifest>\n",
    );
}

fn render_progress_bar(percent: usize, label: &str) {
    let clamped = percent.min(100);
    let width = 28usize;
    let filled = (clamped * width) / 100;
    let bar: String = std::iter::repeat('█')
        .take(filled)
        .chain(std::iter::repeat('░').take(width - filled))
        .collect();
    let short_label: String = label.chars().take(36).collect();
    print!("\r[{bar}] {clamped:3}%  {short_label:<36}");
    let _ = std::io::stdout().flush();
}

pub fn run_gradle_build(
    project_dir: &Path,
    signing_enabled: bool,
    cfg: &PersistedToolConfig,
) -> Option<PathBuf> {
    ensure_missing_drawables(project_dir);
    normalize_gradle_build_compatibility(project_dir);

    let gradle_file = fs::read_to_string(project_dir.join("app").join("build.gradle.kts"))
        .unwrap_or_default();
    if gradle_file.contains("com.google.gms.google-services") {
        let gs_path = project_dir.join("app").join("google-services.json");
        if !gs_path.is_file() {
            eprintln!(
                "[INFO] Firebase plugin is active, but google-services.json was not found at: {}",
                gs_path.display()
            );
            eprintln!("[INFO] Drop google-services.json into that folder and run the build again.");
            return None;
        }
    }

    let gradle_cmd = find_gradle_bin(cfg).unwrap_or_else(|| {
        if cfg!(windows) && project_dir.join("gradlew.bat").is_file() {
            project_dir.join("gradlew.bat").to_string_lossy().to_string()
        } else if !cfg!(windows) && project_dir.join("gradlew").is_file() {
            project_dir.join("gradlew").to_string_lossy().to_string()
        } else {
            "gradle".to_string()
        }
    });

    let task = if signing_enabled {
        "assembleRelease"
    } else {
        "assembleDebug"
    };

    let gradle_home = PathBuf::from(&cfg.preferred_drive)
        .join("AndroidToolchain")
        .join("gradle-home");
    let _ = fs::create_dir_all(&gradle_home);

    let log_file_path = project_dir.join("build.log");
    let mut log_file = fs::File::create(&log_file_path).ok();

    let mut cmd = Command::new(&gradle_cmd);
    cmd.arg(task)
        .arg("--console=plain")
        .env("GRADLE_USER_HOME", &gradle_home)
        .current_dir(project_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if let Some(jh) = find_jdk17_home(cfg) {
        cmd.env("JAVA_HOME", &jh);
        let java_home_slash = jh.to_string_lossy().replace('\\', "/");
        cmd.arg(format!("-Dorg.gradle.java.home={java_home_slash}"));
    } else {
        cmd.env_remove("JAVA_HOME");
    }

    let sdk_dir_resolved = find_android_sdk_dir(cfg).or_else(|| {
        if !cfg.sdk_dir.trim().is_empty() {
            Some(PathBuf::from(cfg.sdk_dir.trim()))
        } else {
            let fallback = PathBuf::from(&cfg.preferred_drive)
                .join("AndroidToolchain")
                .join("android-sdk");
            if fallback.is_dir() {
                Some(fallback)
            } else {
                None
            }
        }
    });

    if let Some(ref sdk) = sdk_dir_resolved {
        let escaped_sdk = sdk
            .to_string_lossy()
            .replace('\\', "\\\\")
            .replace(':', "\\:");
        let _ = fs::write(
            project_dir.join("local.properties"),
            format!("sdk.dir={escaped_sdk}\n"),
        );
        cmd.env("ANDROID_HOME", sdk);
        cmd.env("ANDROID_SDK_ROOT", sdk);
    }

    println!("\nBuilding `{task}` in {}...", project_dir.display());
    render_progress_bar(5, "Starting Gradle...");

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            render_progress_bar(0, "Spawn failed");
            println!();
            eprintln!("[FAILED] Could not start `{gradle_cmd}`: {err}");
            eprintln!("Output folder: {}", project_dir.display());
            return None;
        }
    };

    let mut tasks_seen = 0usize;
    let mut last_error_lines: Vec<String> = Vec::new();

    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            if let Some(f) = log_file.as_mut() {
                let _ = writeln!(f, "{line}");
            }
            let trimmed = line.trim();
            if let Some(task_name) = trimmed.strip_prefix("> Task ") {
                tasks_seen += 1;
                let pct = (tasks_seen * 4).min(95);
                render_progress_bar(pct, task_name);
            } else if trimmed.starts_with("FAILURE:")
                || trimmed.contains("error:")
                || trimmed.contains("FAILED")
            {
                if last_error_lines.len() >= 8 {
                    last_error_lines.remove(0);
                }
                last_error_lines.push(trimmed.to_string());
            }
        }
    }

    if let Some(stderr) = child.stderr.take() {
        let reader = BufReader::new(stderr);
        for line in reader.lines().map_while(Result::ok) {
            if let Some(f) = log_file.as_mut() {
                let _ = writeln!(f, "[STDERR] {line}");
            }
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                if last_error_lines.len() >= 8 {
                    last_error_lines.remove(0);
                }
                last_error_lines.push(trimmed.to_string());
            }
        }
    }

    match child.wait() {
        Ok(st) if st.success() => {
            render_progress_bar(100, "Build complete");
            println!();

            let apk_path = if signing_enabled {
                project_dir
                    .join("app")
                    .join("build")
                    .join("outputs")
                    .join("apk")
                    .join("release")
                    .join("app-release.apk")
            } else {
                project_dir
                    .join("app")
                    .join("build")
                    .join("outputs")
                    .join("apk")
                    .join("debug")
                    .join("app-debug.apk")
            };

            let export_dir = project_dir.join("dist");
            let _ = fs::create_dir_all(&export_dir);
            if apk_path.is_file() {
                let exported_apk = export_dir.join(
                    apk_path
                        .file_name()
                        .unwrap_or_else(|| std::ffi::OsStr::new("app.apk")),
                );
                let _ = fs::copy(&apk_path, &exported_apk);
                println!("[DONE] APK built successfully.");
                println!("Output folder: {}", export_dir.display());
                println!("APK file:      {}", exported_apk.display());
                return Some(exported_apk);
            }

            println!("[DONE] Gradle `{task}` completed.");
            println!("Output folder: {}", export_dir.display());
            None
        }
        Ok(st) => {
            render_progress_bar(100, "Build failed");
            println!();
            eprintln!("[FAILED] Gradle `{task}` exited with {st}.");
            eprintln!("Output folder: {}", project_dir.display());
            eprintln!("Full log saved to: {}", log_file_path.display());
            for err_line in last_error_lines {
                eprintln!("  {err_line}");
            }
            None
        }
        Err(err) => {
            render_progress_bar(100, "Build error");
            println!();
            eprintln!("[FAILED] Error waiting for Gradle: {err}");
            eprintln!("Output folder: {}", project_dir.display());
            eprintln!("Full log saved to: {}", log_file_path.display());
            None
        }
    }
}

fn extract_google_services_packages(gs_json: &str) -> Vec<String> {
    let mut pkgs = Vec::new();
    let needle = "\"package_name\"";
    let mut rest = gs_json;
    while let Some(idx) = rest.find(needle) {
        let after_key = &rest[idx + needle.len()..];
        if let Some(colon_idx) = after_key.find(':') {
            let after_colon = after_key[colon_idx + 1..].trim_start();
            if let Some(after_open) = after_colon.strip_prefix('"') {
                if let Some(end_quote) = after_open.find('"') {
                    let pkg = after_open[..end_quote].trim();
                    if !pkg.is_empty() && !pkgs.iter().any(|p| p == pkg) {
                        pkgs.push(pkg.to_string());
                    }
                    rest = &after_open[end_quote + 1..];
                    continue;
                }
            }
        }
        rest = after_key;
    }
    pkgs
}

fn rewrite_quoted_assignment(content: &str, key: &str, new_val: &str) -> String {
    let prefix = format!("{key} = \"");
    let mut out = String::with_capacity(content.len() + 32);
    for line in content.lines() {
        let trimmed = line.trim_start();
        if let Some(after_prefix) = trimmed.strip_prefix(&prefix) {
            if let Some(end_quote) = after_prefix.find('"') {
                let indent_len = line.len() - trimmed.len();
                let indent = &line[..indent_len];
                let suffix = &after_prefix[end_quote + 1..];
                out.push_str(&format!("{indent}{prefix}{new_val}\"{suffix}\n"));
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn normalize_gradle_build_compatibility(project_dir: &Path) {
    let gradle_path = project_dir.join("app").join("build.gradle.kts");
    let Ok(mut content) = fs::read_to_string(&gradle_path) else {
        return;
    };
    let mut changed = false;

    let lines: Vec<&str> = content.lines().collect();
    let mut filtered: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        let t = lines[i].trim();
        if t.starts_with("kotlinOptions") && t.contains('{') {
            let mut depth: i32 = t.matches('{').count() as i32 - t.matches('}').count() as i32;
            i += 1;
            while i < lines.len() && depth > 0 {
                depth += lines[i].matches('{').count() as i32;
                depth -= lines[i].matches('}').count() as i32;
                i += 1;
            }
            changed = true;
            continue;
        }
        filtered.push(lines[i].to_string());
        i += 1;
    }
    if changed {
        content = filtered.join("\n") + "\n";
    }

    if !content.contains("compilerOptions") || !content.contains("JvmTarget.JVM_17") {
        content.push_str(
            "\nkotlin {\n    compilerOptions {\n        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)\n    }\n}\n",
        );
        changed = true;
    }

    let gs_path = project_dir.join("app").join("google-services.json");
    if let Ok(gs_text) = fs::read_to_string(&gs_path) {
        let pkgs = extract_google_services_packages(&gs_text);
        if !pkgs.is_empty() {
            let current_app_id = content.lines().find_map(|l| {
                let s = l.trim();
                s.strip_prefix("applicationId = \"")
                    .and_then(|r| r.strip_suffix('"'))
                    .map(|v| v.to_string())
            });
            let matches_existing = current_app_id
                .as_ref()
                .map(|id| pkgs.iter().any(|p| p == id))
                .unwrap_or(false);
            if !matches_existing {
                let chosen = current_app_id
                    .as_deref()
                    .and_then(|id| {
                        pkgs.iter()
                            .find(|p| p.starts_with(id) || id.starts_with(p.as_str()))
                            .cloned()
                    })
                    .or_else(|| {
                        pkgs.iter()
                            .find(|p| p.starts_with("com.ts.tsx"))
                            .cloned()
                    })
                    .unwrap_or_else(|| pkgs[0].clone());

                let updated = rewrite_quoted_assignment(&content, "applicationId", &chosen);
                let updated = rewrite_quoted_assignment(&updated, "namespace", &chosen);
                if updated != content {
                    println!(
                        "[INFO] Aligned build.gradle.kts package to '{}' from google-services.json",
                        chosen
                    );
                    content = updated;
                    changed = true;
                }
            }
        }
    }

    let current_compile_sdk = content.lines().find_map(|l| {
        let s = l.trim().strip_prefix("compileSdk = ")?.trim().trim_end_matches(';').trim();
        s.parse::<u32>().ok()
    });
    if current_compile_sdk.map(|v| v <= 37).unwrap_or(false) {
        let updated = content.lines().map(|line| {
            let trimmed = line.trim_start();
            if trimmed.starts_with("compileSdk = ") {
                let indent = &line[..line.len() - trimmed.len()];
                format!("{indent}compileSdk {{ version = release(37) {{ minorApiLevel = 0 }} }}")
            } else {
                line.to_string()
            }
        }).collect::<Vec<_>>().join("\n") + "\n";
        if updated != content {
            println!("[INFO] Bumped compileSdk to 37 in build.gradle.kts for Compose/AndroidX metadata compatibility");
            content = updated;
            changed = true;
        }
    }
    if changed {
        let _ = fs::write(&gradle_path, content);
    }
}
fn parse_semver_tuple(v: &str) -> (u32, u32, u32) {
    let mut parts = v.split('.').map(|p| {
        let digits: String = p.chars().take_while(|c| c.is_ascii_digit()).collect();
        digits.parse::<u32>().unwrap_or(0)
    });
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn ensure_min_agp_version(current: &str, min_required: &str) -> String {
    if parse_semver_tuple(current) < parse_semver_tuple(min_required) {
        min_required.to_string()
    } else {
        current.to_string()
    }
}
