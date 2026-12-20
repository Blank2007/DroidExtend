//! Build script for `dx-app`: embeds `DroidExtend.ico` into the Windows
//! executable as a native icon resource.
//!
//! Windows Explorer, the taskbar, and shortcuts take an executable's icon from
//! its `RT_GROUP_ICON` resource.  The Rust toolchain does not ship `rc.exe` or a
//! resource compiler, so this script writes a minimal `.res` file directly from
//! the ICO container and hands it to the linker through `rustc-link-arg-bin`.
//! The same icon is also compiled into `dx-shell` (`include_bytes!`) for live
//! window and tray icons, so both the file icon and the runtime icon stay in
//! sync.

use std::env;
use std::fs;
use std::path::PathBuf;

const ICON_REL_PATH: &str = "../../DroidExtend.ico";
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RESOURCE_MEMORY_FLAGS: u16 = 0x1030;
const RESOURCE_LANG_ID: u16 = 0x0409;
const RESOURCE_HEADER_SIZE: u32 = 32;

struct IcoEntry<'a> {
    width: u8,
    height: u8,
    color_count: u8,
    planes: u16,
    bit_count: u16,
    data: &'a [u8],
}

fn main() {
    let manifest_dir =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is set by cargo"));
    let icon_path = manifest_dir.join(ICON_REL_PATH);
    println!("cargo:rerun-if-changed={}", icon_path.display());
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let icon = match fs::read(&icon_path) {
        Ok(bytes) => bytes,
        Err(error) => {
            println!(
                "cargo:warning=could not read {}: {error}; building without an embedded icon",
                icon_path.display()
            );
            return;
        }
    };
    let resource = build_resource(&icon).unwrap_or_else(|error| {
        panic!(
            "failed to generate icon resource from {}: {error}",
            icon_path.display()
        )
    });
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR is set by cargo"));
    let res_path = out_dir.join("app_icon.res");
    fs::write(&res_path, resource)
        .unwrap_or_else(|error| panic!("failed to write {}: {error}", res_path.display()));
    println!("cargo:rustc-link-arg-bin=dx-app={}", res_path.display());
}

/// Parses an ICO container into its image entries.
fn parse_ico(data: &[u8]) -> Result<Vec<IcoEntry<'_>>, String> {
    if data.len() < 6 {
        return Err("file is too small for an ICO header".into());
    }
    let reserved = u16::from_le_bytes([data[0], data[1]]);
    let kind = u16::from_le_bytes([data[2], data[3]]);
    let count = u16::from_le_bytes([data[4], data[5]]) as usize;
    if reserved != 0 || kind != 1 {
        return Err("not an ICO file (reserved/type mismatch)".into());
    }
    if count == 0 {
        return Err("ICO file has no images".into());
    }
    let table_end = 6usize
        .checked_add(count.checked_mul(16).ok_or("ICO entry count overflow")?)
        .ok_or("ICO entry table overflow")?;
    if data.len() < table_end {
        return Err("ICO entry table is truncated".into());
    }
    let mut entries = Vec::with_capacity(count);
    for index in 0..count {
        let at = 6 + index * 16;
        let width = data[at];
        let height = data[at + 1];
        let color_count = data[at + 2];
        let planes = u16::from_le_bytes([data[at + 4], data[at + 5]]);
        let bit_count = u16::from_le_bytes([data[at + 6], data[at + 7]]);
        let size =
            u32::from_le_bytes([data[at + 8], data[at + 9], data[at + 10], data[at + 11]]) as usize;
        let offset =
            u32::from_le_bytes([data[at + 12], data[at + 13], data[at + 14], data[at + 15]])
                as usize;
        let end = offset.checked_add(size).ok_or("ICO image range overflow")?;
        if size == 0 || offset < table_end || end > data.len() {
            return Err(format!("ICO image {index} points outside the file"));
        }
        entries.push(IcoEntry {
            width,
            height,
            color_count,
            planes,
            bit_count,
            data: &data[offset..end],
        });
    }
    Ok(entries)
}

/// Builds a `.res` file containing the ICO images and their group icon.
fn build_resource(icon: &[u8]) -> Result<Vec<u8>, String> {
    let entries = parse_ico(icon)?;
    let count = u16::try_from(entries.len()).map_err(|_| "too many ICO images".to_string())?;
    let mut out = Vec::new();
    // The first 32 bytes are a null resource entry; the linker reads the rest.
    push_resource_header(&mut out, 0, 0, 0);
    for (index, entry) in entries.iter().enumerate() {
        let id = (index + 1) as u16;
        push_resource_header(&mut out, entry.data.len() as u32, RT_ICON, id);
        out.extend_from_slice(entry.data);
        pad_to_dword(&mut out);
    }
    let mut group = Vec::new();
    group.extend_from_slice(&0u16.to_le_bytes()); // reserved
    group.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    group.extend_from_slice(&count.to_le_bytes());
    for (index, entry) in entries.iter().enumerate() {
        let id = (index + 1) as u16;
        group.push(entry.width);
        group.push(entry.height);
        group.push(entry.color_count);
        group.push(0); // reserved
        group.extend_from_slice(&entry.planes.to_le_bytes());
        group.extend_from_slice(&entry.bit_count.to_le_bytes());
        group.extend_from_slice(&(entry.data.len() as u32).to_le_bytes());
        group.extend_from_slice(&id.to_le_bytes());
    }
    push_resource_header(&mut out, group.len() as u32, RT_GROUP_ICON, 1);
    out.extend_from_slice(&group);
    pad_to_dword(&mut out);
    Ok(out)
}

fn push_resource_header(out: &mut Vec<u8>, data_size: u32, resource_type: u16, resource_id: u16) {
    out.extend_from_slice(&data_size.to_le_bytes());
    out.extend_from_slice(&RESOURCE_HEADER_SIZE.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&resource_type.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&resource_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    out.extend_from_slice(&RESOURCE_MEMORY_FLAGS.to_le_bytes());
    out.extend_from_slice(&RESOURCE_LANG_ID.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // Version
    out.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
}

fn pad_to_dword(out: &mut Vec<u8>) {
    while out.len() % 4 != 0 {
        out.push(0);
    }
}
