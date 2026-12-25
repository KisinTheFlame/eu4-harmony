//! Links a standard Windows `VS_VERSION_INFO` resource into
//! `eu4_harmony_crash_dumps.dll` with an independent handler version (decoupled
//! from core releases so core-only bumps do not churn its metadata) and
//! delay-loads `dbghelp.dll` so `MiniDumpWriteDump` is resolved only when a
//! fatal crash callback actually writes a dump.

/// Independent `eu4_harmony_crash_dumps.dll` resource version, decoupled from
/// the workspace's core release version. Bump only when `crash-dumps/` itself
/// changes.
const HANDLER_VERSION: &str = "1.0.0";

fn main() {
    println!("cargo:rustc-cdylib-link-arg=/DELAYLOAD:dbghelp.dll");
    println!("cargo:rustc-cdylib-link-arg=delayimp.lib");
    eu4_harmony_winres::emit_cdylib(&eu4_harmony_winres::VersionInfo::harmony(
        HANDLER_VERSION,
        "Harmony Crash Dump Handler for Europa Universalis IV",
        "eu4_harmony_crash_dumps.dll",
    ));
}
