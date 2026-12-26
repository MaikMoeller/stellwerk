//! The list of third-party libraries that `stellwerk-agent licenses` prints. Release builds name
//! it in STELLWERK_LICENSES (written by scripts/third-party-licenses.py); any other build says so.

use std::path::PathBuf;
use std::{env, fs};

fn main() {
    println!("cargo::rerun-if-env-changed=STELLWERK_LICENSES");
    let list = match env::var_os("STELLWERK_LICENSES") {
        Some(file) => {
            let file = PathBuf::from(file);
            println!("cargo::rerun-if-changed={}", file.display());
            fs::read(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()))
        }
        None => b"This build of the agent carries no list of its third-party libraries. \
                  Create it with scripts/third-party-licenses.py; released agents have it.\n"
            .to_vec(),
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    fs::write(out.join("licenses.txt"), list).expect("the list is written");
}
