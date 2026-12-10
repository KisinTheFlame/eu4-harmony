//! Generates one forwarding stub per version.dll export, tells the linker to
//! export it under the original name and ordinal, and links a standard Windows
//! `VS_VERSION_INFO` resource (`ProductName = "Harmony"`) into `version.dll`.
//! The stub list comes from `version-exports.txt`, extracted from the System32
//! version.dll export table.
use std::{env, fmt::Write as _, fs, path::PathBuf};

fn push_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_utf16_nul(buf: &mut Vec<u8>, s: &str) {
    for unit in s.encode_utf16() {
        push_u16(buf, unit);
    }
    push_u16(buf, 0);
}

fn pad4(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}

/// Aligns `buf` to a 4-byte boundary, writes a Win32 version-resource node
/// header (`wLength`, `wValueLength`, `wType`, `szKey`, 4-byte padding), runs
/// `body`, and patches `wLength` (excluding any inter-sibling padding before
/// the next node, matching `rc.exe` and `VerQueryValueW`).
fn version_node(buf: &mut Vec<u8>, key: &str, value_length: u16, node_type: u16, body: impl FnOnce(&mut Vec<u8>)) {
    pad4(buf);
    let start = buf.len();
    push_u16(buf, 0);
    push_u16(buf, value_length);
    push_u16(buf, node_type);
    push_utf16_nul(buf, key);
    pad4(buf);
    body(buf);
    let len = u16::try_from(buf.len() - start).expect("version resource node fits in u16");
    buf[start..start + 2].copy_from_slice(&len.to_le_bytes());
}

fn parse_version(version: &str) -> (u16, u16, u16) {
    let core = version.split(['-', '+']).next().unwrap_or(version);
    let mut parts = core.split('.').map(|p| p.parse::<u16>().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0), parts.next().unwrap_or(0))
}

/// Builds a 32-bit Windows `.res` binary containing one `RT_VERSION`
/// (`VS_VERSION_INFO`) resource with standard metadata and
/// `ProductName = "Harmony"`.
fn build_version_res(pkg_version: &str) -> Vec<u8> {
    let (major, minor, patch) = parse_version(pkg_version);
    let ver_ms = (u32::from(major) << 16) | u32::from(minor);
    let ver_ls = u32::from(patch) << 16;

    let mut info = Vec::new();
    // VS_VERSIONINFO (wValueLength = 52 bytes for VS_FIXEDFILEINFO, wType = 0 binary).
    version_node(&mut info, "VS_VERSION_INFO", 52, 0, |buf| {
        push_u32(buf, 0xFEEF_04BD); // dwSignature
        push_u32(buf, 0x0001_0000); // dwStrucVersion
        push_u32(buf, ver_ms); // dwFileVersionMS
        push_u32(buf, ver_ls); // dwFileVersionLS
        push_u32(buf, ver_ms); // dwProductVersionMS
        push_u32(buf, ver_ls); // dwProductVersionLS
        push_u32(buf, 0x0000_003F); // dwFileFlagsMask (VS_FFI_FILEFLAGSMASK)
        push_u32(buf, 0); // dwFileFlags
        push_u32(buf, 0x0004_0004); // dwFileOS (VOS_NT_WINDOWS32)
        push_u32(buf, 0x0000_0002); // dwFileType (VFT_DLL)
        push_u32(buf, 0); // dwFileSubtype
        push_u32(buf, 0); // dwFileDateMS
        push_u32(buf, 0); // dwFileDateLS

        let strings = [
            ("FileDescription", "Harmony for Europa Universalis IV"),
            ("FileVersion", pkg_version),
            ("InternalName", "version.dll"),
            ("LegalCopyright", "MIT License"),
            ("OriginalFilename", "version.dll"),
            ("ProductName", "Harmony"),
            ("ProductVersion", pkg_version),
        ];

        version_node(buf, "StringFileInfo", 0, 1, |buf| {
            // English (US) 0x0409 + Unicode 0x04B0.
            version_node(buf, "040904B0", 0, 1, |buf| {
                for (key, value) in strings {
                    let units = u16::try_from(value.encode_utf16().count() + 1).expect("string length fits in u16");
                    version_node(buf, key, units, 1, |buf| {
                        push_utf16_nul(buf, value);
                    });
                }
            });
        });

        version_node(buf, "VarFileInfo", 0, 1, |buf| {
            version_node(buf, "Translation", 4, 0, |buf| {
                push_u16(buf, 0x0409); // en-US
                push_u16(buf, 0x04B0); // Unicode (1200)
            });
        });
    });

    let mut res = Vec::with_capacity(64 + info.len() + 4);
    // 32-byte empty header marking a 32-bit Windows .res file.
    push_u32(&mut res, 0); // DataSize
    push_u32(&mut res, 32); // HeaderSize
    push_u16(&mut res, 0xFFFF);
    push_u16(&mut res, 0); // TYPE = 0
    push_u16(&mut res, 0xFFFF);
    push_u16(&mut res, 0); // NAME = 0
    push_u32(&mut res, 0); // DataVersion
    push_u16(&mut res, 0); // MemoryFlags
    push_u16(&mut res, 0); // LanguageId
    push_u32(&mut res, 0); // Version
    push_u32(&mut res, 0); // Characteristics

    // RT_VERSION (16), ID 1 (VS_VERSION_INFO).
    push_u32(&mut res, u32::try_from(info.len()).expect("version info fits in u32"));
    push_u32(&mut res, 32); // HeaderSize
    push_u16(&mut res, 0xFFFF);
    push_u16(&mut res, 16); // RT_VERSION
    push_u16(&mut res, 0xFFFF);
    push_u16(&mut res, 1); // VS_VERSION_INFO
    push_u32(&mut res, 0); // DataVersion
    push_u16(&mut res, 0x0030); // MOVEABLE | PURE
    push_u16(&mut res, 0x0409); // en-US
    push_u32(&mut res, 0); // Version
    push_u32(&mut res, 0); // Characteristics
    res.extend_from_slice(&info);
    pad4(&mut res);
    res
}

fn main() {
    assert_eq!(env::var("CARGO_CFG_TARGET_OS").unwrap(), "windows");
    assert_eq!(env::var("CARGO_CFG_TARGET_ARCH").unwrap(), "x86_64");
    println!("cargo:rerun-if-changed=version-exports.txt");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");
    let list = fs::read_to_string("version-exports.txt").expect("version-exports.txt");
    let mut names = Vec::new();
    for line in list.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("# ") {
            continue;
        }
        let mut parts = line.split_whitespace();
        let name = parts.next().unwrap().to_string();
        let ordinal: u32 = parts.next().unwrap().parse().expect("ordinal");
        names.push((name, ordinal));
    }
    let count = names.len();

    let mut asm = String::from(".text\n");
    let mut table = String::new();
    for (i, (name, ordinal)) in names.iter().enumerate() {
        // Lazily resolve the real export on first call, preserving the caller's
        // integer argument registers; version.dll takes no floating-point arguments.
        write!(
            asm,
            "\
.globl eu4h_stub_{i}
.p2align 4
eu4h_stub_{i}:
    mov rax, qword ptr [rip + {{table}} + {off}]
    test rax, rax
    jnz 1f
    push rcx
    push rdx
    push r8
    push r9
    sub rsp, 40
    mov ecx, {i}
    call {{resolve}}
    add rsp, 40
    pop r9
    pop r8
    pop rdx
    pop rcx
1:  jmp rax
",
            off = i * 8
        )
        .unwrap();
        let export = if let Some(ordinal_only) = name.strip_prefix('#') {
            format!("eu4h_ordinal_{ordinal_only}=eu4h_stub_{i},@{ordinal},NONAME")
        } else {
            format!("{name}=eu4h_stub_{i},@{ordinal}")
        };
        println!("cargo:rustc-cdylib-link-arg=/EXPORT:{export}");
        writeln!(table, "    {:?},", name).unwrap();
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(
        out.join("stubs.rs"),
        format!(
            "pub const EXPORT_COUNT: usize = {count};\n\
             pub static EXPORT_NAMES: [&str; {count}] = [\n{table}];\n\
             ::core::arch::global_asm!(r#\"\n{asm}\"#, table = sym TABLE, resolve = sym resolve);\n"
        ),
    )
    .unwrap();

    let pkg_version = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
    let res_path = out.join("version_info.res");
    fs::write(&res_path, build_version_res(&pkg_version)).unwrap();
    println!("cargo:rustc-cdylib-link-arg={}", res_path.display());
}
