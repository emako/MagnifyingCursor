use flate2::{Compression, write::ZlibEncoder};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

fn main() {
    println!("cargo:rerun-if-changed=../cursor");
    println!("cargo:rerun-if-changed=../scripts/locales.json");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let root = Path::new("../cursor");
    let translations: serde_json::Value =
        serde_json::from_slice(&fs::read("../scripts/locales.json").unwrap()).unwrap();
    let mut generated = String::from("pub static FILES: &[Cursor] = &[\n");
    let mut paths = Vec::new();
    for folder in ["windows", "windows-shadow"] {
        let dir = root.join(folder);
        // The INF lists the 17 Windows roles in Mouse Properties order.
        let inf = fs::read_to_string(dir.join("Install.inf")).unwrap();
        let mut names: Vec<_> = inf
            .split_once("[CursorFiles]")
            .unwrap()
            .1
            .lines()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        assert_eq!(names.len(), 17);
        let mut extras: Vec<_> = fs::read_dir(dir.join("extras"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|s| s.ends_with(".cur") || s.ends_with(".ani"))
            .map(|s| format!("extras/{s}"))
            .collect();
        extras.sort();
        names.extend(extras);
        if paths.is_empty() {
            paths = names;
        } else {
            assert_eq!(paths, names);
        }
    }
    for (i, path) in paths.iter().enumerate() {
        let stem = Path::new(path).file_stem().unwrap().to_str().unwrap();
        let labels = ["en", "zh-CN", "zh-TW", "ja"]
            .map(|lang| translations[lang]["cursors"][stem].as_str().unwrap());
        generated.push_str(&format!(
            "Cursor {{ path: {path:?}, labels: {labels:?}, packed: ["
        ));
        for folder in ["windows", "windows-shadow"] {
            let data = fs::read(root.join(folder).join(path)).unwrap();
            let name = format!("/{folder}-{i}.z");
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
            encoder.write_all(&data).unwrap();
            fs::write(out.join(&name[1..]), encoder.finish().unwrap()).unwrap();
            generated.push_str(&format!(
                "include_bytes!(concat!(env!(\"OUT_DIR\"), {name:?})),"
            ));
        }
        generated.push_str("]},\n");
    }
    generated.push_str("];");
    fs::write(out.join("files.rs"), generated).unwrap();

    // CUR and ICO share the same DIBs. Replace hotspots with planes and bit depth.
    let mut ico = fs::read(root.join("windows-shadow/arrow.cur")).unwrap();
    ico[2] = 1;
    for i in 0..ico[4] as usize {
        let offset = 10 + i * 16;
        ico[offset..offset + 4].copy_from_slice(&[1, 0, 32, 0]);
    }
    let icon = out.join("cursor.ico");
    fs::write(&icon, ico).unwrap();
    winresource::WindowsResource::new()
        .set_icon(icon.to_str().unwrap())
        .set("FileDescription", "macOS Cursors for Windows")
        .set("ProductName", "macOS Cursors")
        .compile()
        .unwrap();
}
