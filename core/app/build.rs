//! Links a standard Windows `VS_VERSION_INFO` resource into `eu4_harmony_core.dll`
//! and delay-loads `dbghelp.dll` for the out-of-process WER crash-dump callback.
use std::env;

fn main() {
    println!("cargo:rustc-cdylib-link-arg=/DELAYLOAD:dbghelp.dll");
    println!("cargo:rustc-cdylib-link-arg=delayimp.lib");
    let pkg_version = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
    eu4_harmony_winres::emit_cdylib(&eu4_harmony_winres::VersionInfo::harmony(&pkg_version, "Harmony Core for Europa Universalis IV", "eu4_harmony_core.dll"));
}
