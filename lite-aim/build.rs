use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// Procedurally generates a 32x32 32-bit BGRA `.ico` (dark slate disc + cyan crosshair).
fn generate_icon_ico(size: usize) -> Vec<u8> {
    let mut bgra = Vec::with_capacity(size * size * 4);
    let half = (size as f32 - 1.0) * 0.5;
    let max_r = size as f32 * 0.46;

    // ICO stores XOR bitmap bottom-up (row size-1 down to 0)
    for y in (0..size).rev() {
        for x in 0..size {
            let dx = x as f32 - half;
            let dy = y as f32 - half;
            let dist = (dx * dx + dy * dy).sqrt();

            let (r, g, b, a) = if dist > max_r {
                (0u8, 0u8, 0u8, 0u8)
            } else if dist > max_r - 2.0 {
                // Crisp outer cyan ring
                (0, 229, 255, 255)
            } else {
                // Crosshair ticks and center dot
                let in_ring = (dist - max_r * 0.58).abs() < 1.3;
                let in_dot = dist < 2.2;
                let on_h_tick = dy.abs() < 1.1 && dx.abs() > 4.2 && dx.abs() < max_r * 0.80;
                let on_v_tick = dx.abs() < 1.1 && dy.abs() > 4.2 && dy.abs() < max_r * 0.80;
                if in_dot {
                    (60, 255, 130, 255)
                } else if in_ring || on_h_tick || on_v_tick {
                    (0, 229, 255, 255)
                } else {
                    (18, 24, 34, 255)
                }
            };

            bgra.push(b);
            bgra.push(g);
            bgra.push(r);
            bgra.push(a);
        }
    }

    // 1-bit AND mask (all zeros since alpha channel carries transparency)
    let mask_row_bytes = ((size + 31) / 32) * 4;
    let mask_bytes = mask_row_bytes * size;
    let dib_header_len = 40u32;
    let image_size = dib_header_len + (bgra.len() + mask_bytes) as u32;

    let mut ico = Vec::with_capacity(6 + 16 + image_size as usize);

    // ICONDIR
    ico.extend_from_slice(&0u16.to_le_bytes()); // reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // type: 1 = icon
    ico.extend_from_slice(&1u16.to_le_bytes()); // count: 1 image

    // ICONDIRENTRY
    ico.push(size as u8); // width
    ico.push(size as u8); // height
    ico.push(0); // color count
    ico.push(0); // reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // planes
    ico.extend_from_slice(&32u16.to_le_bytes()); // bit count
    ico.extend_from_slice(&image_size.to_le_bytes()); // bytes in res
    ico.extend_from_slice(&22u32.to_le_bytes()); // offset (6 + 16)

    // BITMAPINFOHEADER
    ico.extend_from_slice(&dib_header_len.to_le_bytes());
    ico.extend_from_slice(&(size as i32).to_le_bytes());
    ico.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // doubled height for XOR+AND
    ico.extend_from_slice(&1u16.to_le_bytes()); // planes
    ico.extend_from_slice(&32u16.to_le_bytes()); // bpp
    ico.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    ico.extend_from_slice(&((bgra.len() + mask_bytes) as u32).to_le_bytes());
    ico.extend_from_slice(&0i32.to_le_bytes());
    ico.extend_from_slice(&0i32.to_le_bytes());
    ico.extend_from_slice(&0u32.to_le_bytes());
    ico.extend_from_slice(&0u32.to_le_bytes());

    ico.extend_from_slice(&bgra);
    ico.resize(ico.len() + mask_bytes, 0);
    ico
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" || target_env != "gnu" {
        return;
    }

    let out_dir = match env::var_os("OUT_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => return,
    };

    let ico_path = out_dir.join("lite_aim.ico");
    let rc_path = out_dir.join("lite_aim.rc");
    let obj_path = out_dir.join("lite_aim_res.o");

    if let Err(err) = fs::write(&ico_path, generate_icon_ico(32)) {
        println!("cargo:warning=failed to write lite_aim.ico: {err}");
        return;
    }

    let rc_content = r#"1 ICON "lite_aim.ico"

1 VERSIONINFO
FILEVERSION 1,0,0,0
PRODUCTVERSION 1,0,0,0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "lite-aim\0"
            VALUE "FileDescription", "lite-aim - Lightweight 3D Aim Trainer\0"
            VALUE "FileVersion", "1.0.0.0\0"
            VALUE "InternalName", "lite-aim\0"
            VALUE "OriginalFilename", "lite-aim.exe\0"
            VALUE "ProductName", "lite-aim\0"
            VALUE "ProductVersion", "1.0.0.0\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#;

    if let Err(err) = fs::write(&rc_path, rc_content) {
        println!("cargo:warning=failed to write lite_aim.rc: {err}");
        return;
    }

    match Command::new("windres")
        .current_dir(&out_dir)
        .args(["-i", "lite_aim.rc", "-o", "lite_aim_res.o", "-O", "coff"])
        .status()
    {
        Ok(status) if status.success() && obj_path.exists() => {
            println!("cargo:rustc-link-arg={}", obj_path.display());
        }
        Ok(status) => {
            println!("cargo:warning=windres exited with status {status}; skipping icon embedding.");
        }
        Err(err) => {
            println!("cargo:warning=windres not available ({err}); skipping icon embedding.");
        }
    }
}
