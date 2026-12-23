//! Build information for `--version` and the JSON `software` block, shared
//! with the other surface: see `crates/build_info.rs`. On Windows, also the
//! program's icon and name, for Explorer, shortcuts and pins.

mod build_info {
    include!("../build_info.rs");
}

fn main() {
    build_info::main();
    #[cfg(windows)]
    windows_program();
}

/// Put the brand's icon and the app's name in the Windows program.
#[cfg(windows)]
fn windows_program() {
    let icon = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("timegrapher.ico");
    std::fs::write(&icon, ico()).unwrap();
    winresource::WindowsResource::new()
        .set_icon(icon.to_str().unwrap())
        .set("FileDescription", "Open Timegrapher")
        .set("ProductName", "Open Timegrapher")
        .compile()
        .unwrap();
}

/// The brand's icon pictures, unchanged, in one `.ico` file: a header, a
/// 16-byte entry for each picture, then the pictures.
#[cfg(windows)]
fn ico() -> Vec<u8> {
    const SIZES: [u32; 5] = [16, 32, 64, 128, 256];
    let mut head = vec![0, 0, 1, 0, SIZES.len() as u8, 0];
    let mut pictures = Vec::new();
    for size in SIZES {
        let path = format!("../../brand/logo/png/app-icon-{size}.png");
        println!("cargo:rerun-if-changed={path}");
        let png = std::fs::read(path).unwrap();
        let at = 6 + 16 * SIZES.len() + pictures.len();
        // Width and height (0 means 256), no palette, 1 plane, 32 bits.
        head.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        head.extend((png.len() as u32).to_le_bytes());
        head.extend((at as u32).to_le_bytes());
        pictures.extend(png);
    }
    head.extend(pictures);
    head
}
