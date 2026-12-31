use std::{env, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=rust-toolchain.toml");
    println!("cargo:rerun-if-changed=Cargo.toml");
    for (key, name) in [("RUSTC", "rustc"), ("CARGO", "cargo")] {
        let output = Command::new(env::var_os(key).expect(key))
            .arg("--version")
            .output()
            .expect("cannot check DF toolchain");
        let actual = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && actual.starts_with(&format!("{name} 1.100.1 ")),
            "DF requires {name} 1.100.1, got {actual}"
        );
    }
}
