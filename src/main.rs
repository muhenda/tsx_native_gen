mod cli_prompts;
mod codegen_compose;
mod gradle_project;
mod icons;
mod signing;
mod toolchain_usb;
mod tsx_parser;

use cli_prompts::{load_tool_config, parse_config_interactive, OutputMode};
use codegen_compose::emit_compose_files;
use gradle_project::{
    ensure_missing_drawables, ensure_project_names, run_gradle_build, write_android_studio_skeleton,
};
use signing::prepare_signing_keystore;
use std::fs;
use std::path::{Path, PathBuf};
use toolchain_usb::{ensure_tools_available, record_learned_rules, run_live_debug_session};
use tsx_parser::parse_screens_from_input;

fn main() {
    let mut tool_cfg = load_tool_config();
    let mut config = parse_config_interactive();
    ensure_project_names(
        &mut config.app_name,
        &mut config.project_name,
        &mut config.package_name,
    );

    let need_apk = matches!(config.mode, OutputMode::Apk | OutputMode::Both);
    let need_keytool = config.signing.enabled || need_apk;

    let tools_ok = if need_apk || config.live_usb || config.signing.enabled {
        ensure_tools_available(&mut tool_cfg, need_apk, config.live_usb, need_keytool)
    } else {
        false
    };

    let project_dir = if let Some(existing_dir) = &config.existing_project_dir {
        println!(
            "Continuing with existing project: {}",
            existing_dir.display()
        );
        if config.signing.enabled {
            prepare_signing_keystore(existing_dir, &config.signing, &tool_cfg);
        }
        write_android_studio_skeleton(existing_dir, &config, &tool_cfg);
        ensure_missing_drawables(existing_dir);
        existing_dir.clone()
    } else {
        let input_base = if config.input_path.is_dir() {
            config.input_path.clone()
        } else {
            config
                .input_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."))
        };

        let (screens, referenced_assets, learned_rules) =
            parse_screens_from_input(&config.input_path);
        record_learned_rules(&tool_cfg, &learned_rules.tags, &learned_rules.classes);

        let target_dir = PathBuf::from("out").join(&config.project_name);
        if target_dir.exists() {
            let _ = fs::remove_dir_all(&target_dir);
        }

        prepare_signing_keystore(&target_dir, &config.signing, &tool_cfg);
        icons::generate(&config.input_path, &target_dir, std::path::Path::new(r"D:\AndroidToolchain\icon_cache"));
        emit_compose_files(
            &target_dir,
            &config.package_name,
            &screens,
            &input_base,
            &referenced_assets,
        );
        write_android_studio_skeleton(&target_dir, &config, &tool_cfg);
        ensure_missing_drawables(&target_dir);

        println!(
            "\nSource project ready at: {}\nApp Name: {} | Package: {}",
            target_dir.display(),
            config.app_name,
            config.package_name
        );
        target_dir
    };

    let mut built_apk = None;
    if need_apk && tools_ok {
        built_apk = run_gradle_build(&project_dir, config.signing.enabled, &tool_cfg);
    }

    if config.live_usb {
        run_live_debug_session(
            &config.package_name,
            built_apk.as_deref(),
            &project_dir,
            &mut tool_cfg,
            config.deploy_target.clone(),
        );
    } else {
        let status = if !need_apk {
            "DONE (source generated)"
        } else if built_apk.is_some() {
            "DONE (APK built)"
        } else {
            "FAILED (APK not built)"
        };
        println!("\n[{status}] Output folder: {}", project_dir.display());
    }
}
