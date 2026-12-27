//! Puts the icon into the program for Windows: Explorer and shortcuts show it.

use std::path::PathBuf;

const ICON: &str = "assets/app/icon.ico";

/// Kinds of resources in a program for Windows.
const PICTURE: u16 = 3;
const PICTURES: u16 = 14;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICON}");
    // The linker of Visual Studio takes a compiled resource file as it is.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let ico = std::fs::read(ICON).expect("the icon is in the repository");
    let folder = std::env::var_os("OUT_DIR").expect("cargo sets it");
    let at = PathBuf::from(folder).join("icon.res");
    std::fs::write(&at, resources(&ico)).expect("OUT_DIR can be written to");
    println!("cargo:rustc-link-arg-bins={}", at.display());
}

/// The compiled resource file with the pictures of `ico` and the list of them.
fn resources(ico: &[u8]) -> Vec<u8> {
    let number = |at: usize| u32::from_le_bytes([ico[at], ico[at + 1], ico[at + 2], ico[at + 3]]);
    let mut file = Vec::new();
    // It begins with an empty resource, which tells it from the old 16-bit format.
    resource(&mut file, 0, 0, &[]);
    let mut list = ico[..6].to_vec();
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    for id in 1..=count {
        let entry = 6 + 16 * (usize::from(id) - 1);
        let (length, at) = (number(entry + 8) as usize, number(entry + 12) as usize);
        resource(&mut file, PICTURE, id, &ico[at..at + length]);
        // As in the file, but with the number of the picture for where it lies.
        list.extend(&ico[entry..entry + 12]);
        list.extend(id.to_le_bytes());
    }
    resource(&mut file, PICTURES, 1, &list);
    file
}

fn resource(file: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    let length = u32::try_from(data.len()).expect("a small picture");
    file.extend(length.to_le_bytes());
    file.extend(32_u32.to_le_bytes());
    for number in [0xffff, kind, 0xffff, id] {
        file.extend(u16::to_le_bytes(number));
    }
    // Version, flags, language: none.
    file.extend([0; 16]);
    file.extend(data);
    file.resize(file.len().next_multiple_of(4), 0);
}
