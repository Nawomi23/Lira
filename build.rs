use std::{env, fs, path::PathBuf, process::Command};

fn word(v: &mut Vec<u8>, n: u16) {
    v.extend(n.to_le_bytes());
}
fn long(v: &mut Vec<u8>, n: u32) {
    v.extend(n.to_le_bytes());
}
fn block(v: &mut Vec<u8>, ty: u16, id: u16, data: &[u8]) {
    long(v, data.len() as u32);
    long(v, 32);
    word(v, 0xffff);
    word(v, ty);
    word(v, 0xffff);
    word(v, id);
    long(v, 0);
    word(v, if ty == 0 { 0 } else { 0x1030 });
    word(v, 0);
    long(v, 0);
    long(v, 0);
    v.extend(data);
    while v.len() % 4 != 0 {
        v.push(0)
    }
}
fn icon(s: u32) -> Vec<u8> {
    let mut v = vec![];
    for n in [40, s, s * 2, 0x200001, 0, s * s * 4, 0, 0, 0, 0] {
        long(&mut v, n);
    }
    for y in (0..s).rev() {
        for x in 0..s {
            let mut pixel = [0u32; 4];
            for i in 0..4 {
                for j in 0..4 {
                    let a = (x as f32 + (i as f32 + 0.5) / 4.) * 100. / s as f32;
                    let b = (y as f32 + (j as f32 + 0.5) / 4.) * 100. / s as f32;
                    if (a - 50.).abs().sub_clamp().powi(2) + (b - 50.).abs().sub_clamp().powi(2)
                        > 28. * 28.
                    {
                        continue;
                    }
                    let inside = |pts: &[(f32, f32)]| {
                        let mut parity = false;
                        let mut prev = pts[pts.len() - 1];
                        for &(x, y) in pts {
                            if (y > b) != (prev.1 > b)
                                && a < (prev.0 - x) * (b - y) / (prev.1 - y) + x
                            {
                                parity = !parity;
                            }
                            prev = (x, y);
                        }
                        parity
                    };
                    // Obsidian tile, silver L and a four-point star. All sizes share the same outlines.
                    let edge = (a - 50.).abs().max((b - 50.).abs()).max(
                        ((a - 50.).abs().sub_clamp().powi(2) + (b - 50.).abs().sub_clamp().powi(2))
                            .sqrt()
                            + 22.,
                    );
                    let rgb = if inside(&[
                        (34., 20.),
                        (50., 20.),
                        (38., 64.),
                        (81., 64.),
                        (71., 79.),
                        (18., 79.),
                    ]) {
                        let v = 252 - (b * 0.25) as u32;
                        [v, v, v + 3]
                    } else if inside(&[
                        (69., 14.),
                        (74., 31.),
                        (89., 36.),
                        (74., 41.),
                        (69., 57.),
                        (64., 41.),
                        (49., 36.),
                        (64., 31.),
                    ]) {
                        [248, 248, 255]
                    } else if edge > 48.3 {
                        [63, 64, 69]
                    } else {
                        let v = 3 + ((100. - b) * 0.12) as u32;
                        [v, v, v + 2]
                    };
                    for k in 0..3 {
                        pixel[k] += rgb[2 - k];
                    }
                    pixel[3] += 1;
                }
            }
            for k in 0..3 {
                v.push((pixel[k] / pixel[3].max(1)) as u8);
            }
            v.push((255 * pixel[3] / 16) as u8);
        }
    }
    v.resize(v.len() + (s.div_ceil(32) * 4 * s) as usize, 0);
    v
}
trait Radius {
    fn sub_clamp(self) -> Self;
}
impl Radius for f32 {
    fn sub_clamp(self) -> Self {
        (self - 22.).max(0.)
    }
}
fn main() {
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let display = version.strip_suffix(".0").unwrap_or(&version);
    println!("cargo:rustc-env=LIRA_VERSION={display}");
    println!("cargo:rerun-if-changed=build.rs");
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut res = vec![];
    block(&mut res, 0, 0, &[]);
    let sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut group = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut ico = group.clone();
    let mut bitmaps = Vec::new();
    let offset = 6 + 16 * sizes.len();
    for (i, n) in sizes.into_iter().enumerate() {
        let data = icon(n);
        if n == 128 {
            let mut rgba = data[40..40 + 128 * 128 * 4]
                .as_chunks::<512>()
                .0
                .iter()
                .rev()
                .flatten()
                .copied()
                .collect::<Vec<_>>();
            fs::write(path.join("logo.bgra"), &mut rgba).unwrap();
        }
        let id = i as u16 + 1;
        // The shell shortcut and the program use exactly the same nine DIBs.
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        long(&mut ico, data.len() as u32);
        long(&mut ico, (offset + bitmaps.len()) as u32);
        bitmaps.extend_from_slice(&data);
        block(&mut res, 3, id, &data);
        group.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        long(&mut group, data.len() as u32);
        word(&mut group, id);
    }
    ico.extend(bitmaps);
    fs::write(path.join("Lira-1.4.ico"), ico).unwrap();
    block(&mut res, 14, 1, &group);
    let manifest=br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<assemblyIdentity type="win32" name="Lira.Desktop" version="1.4.0.0" processorArchitecture="amd64"/>
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
</assembly>"#;
    block(&mut res, 24, 1, manifest);
    fs::write(path.join("app.res"), res).unwrap();
    let obj = path.join("app.o");
    assert!(Command::new("windres")
        .current_dir(&path)
        .args(["-J", "res", "-O", "coff", "app.res", "app.o"])
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-arg={}", obj.display());
}
