#[path = "src/mark.rs"]
mod mark;
use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=src/mark.rs");
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let sizes = [16usize, 32, 48, 64, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut data = Vec::new();
    for n in sizes {
        let start = data.len();
        for val in [40u32, n as u32, 2 * n as u32, 0x200001, 0, 0, 0, 0, 0, 0] {
            data.extend(val.to_le_bytes());
        }
        for row in mark::pixels(n).chunks_exact(n * 4).rev() {
            for p in row.chunks_exact(4) {
                data.extend([p[2], p[1], p[0], p[3]]);
            }
        }
        data.resize(data.len() + n * n.div_ceil(32) * 4, 0);
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend(((data.len() - start) as u32).to_le_bytes());
        ico.extend(((6 + 16 * sizes.len() + start) as u32).to_le_bytes());
    }
    ico.extend(data);
    fs::write(out.join("keyprism.ico"), ico).unwrap();
    fs::write(out.join("app.rc"), "1 ICON \"keyprism.ico\"\n").unwrap();
    if Command::new("windres")
        .current_dir(&out)
        .args(["app.rc", "-O", "coff", "-o", "icon.o"])
        .status()
        .is_ok_and(|s| s.success())
    {
        println!(
            "cargo:rustc-link-arg-bin=acer-rgb-single-zone={}",
            out.join("icon.o").display()
        );
    } else {
        println!("cargo:warning=Install MinGW windres to embed the shell icon");
    }
}
