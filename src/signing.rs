use crate::cli_prompts::{KeystoreSource, PersistedToolConfig, SigningConfig};
use crate::toolchain_usb::find_keytool_bin;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn prepare_signing_keystore(
    project_dir: &Path,
    signing: &SigningConfig,
    cfg: &PersistedToolConfig,
) -> Option<PathBuf> {
    if !signing.enabled {
        return None;
    }

    let signing_dir = project_dir.join("signing");
    let _ = fs::create_dir_all(&signing_dir);

    let file_name = Path::new(&signing.keystore_file)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("release-key.jks");
    let dest_ks_path = signing_dir.join(file_name);

    match signing.source {
        KeystoreSource::ExistingPc => {
            let src_path = PathBuf::from(&signing.keystore_file);
            if src_path.is_file() {
                if src_path != dest_ks_path {
                    if let Err(e) = fs::copy(&src_path, &dest_ks_path) {
                        eprintln!(
                            "Warning: failed to copy existing keystore from {}: {e}",
                            src_path.display()
                        );
                    } else {
                        println!(
                            "Copied PC keystore to project signing folder: {}",
                            dest_ks_path.display()
                        );
                    }
                }
            } else {
                eprintln!(
                    "Warning: existing PC keystore not found at {}",
                    src_path.display()
                );
            }
        }
        KeystoreSource::ProjectKeystore => {
            if dest_ks_path.is_file() {
                println!(
                    "Reusing existing project keystore: {}",
                    dest_ks_path.display()
                );
            } else {
                eprintln!(
                    "Warning: project keystore not found at {}; generating a new one instead.",
                    dest_ks_path.display()
                );
                generate_new_keystore(&dest_ks_path, signing, cfg);
            }
        }
        KeystoreSource::CreateNew => {
            generate_new_keystore(&dest_ks_path, signing, cfg);
        }
    }

    let props_content = format!(
        "storeFile={}\nstorePassword={}\nkeyAlias={}\nkeyPassword={}\n",
        file_name, signing.store_password, signing.key_alias, signing.key_password
    );
    let _ = fs::write(signing_dir.join("keystore.properties"), props_content);
    Some(dest_ks_path)
}

fn generate_new_keystore(ks_path: &Path, signing: &SigningConfig, cfg: &PersistedToolConfig) {
    if let Some(kt) = find_keytool_bin(cfg) {
        let status = Command::new(&kt)
            .args([
                "-genkeypair",
                "-v",
                "-keystore",
                &ks_path.to_string_lossy(),
                "-alias",
                &signing.key_alias,
                "-keyalg",
                "RSA",
                "-keysize",
                "2048",
                "-validity",
                "10000",
                "-storepass",
                &signing.store_password,
                "-keypass",
                &signing.key_password,
                "-dname",
                &signing.dname,
            ])
            .status();

        match status {
            Ok(st) if st.success() => {
                println!("Exported signing keystore to: {}", ks_path.display());
            }
            _ => {
                if let Some(parent) = ks_path.parent() {
                    eprintln!(
                        "Warning: keytool failed; wrote signing config to {}",
                        parent.display()
                    );
                }
            }
        }
    } else if let Some(parent) = ks_path.parent() {
        eprintln!(
            "Warning: `keytool` not found; prepared signing config at {}",
            parent.display()
        );
    }
}