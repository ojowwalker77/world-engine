//! Builds the vendored iso renderer and TreeGen as static C++ libraries. The shaders come
//! precompiled as SPIR-V (`scripts/iso-shaders.sh` remakes them), so no shader compiler or
//! Vulkan SDK is needed to build: the Vulkan loader is opened at run time.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|e| e == "cpp") {
            out.push(p);
        }
    }
}

/// One header per shader, as the engine expects: `const uint32_t <name>_spirv[]`.
fn shader_headers(spirv: &Path, out: &Path) {
    std::fs::create_dir_all(out).unwrap();
    let mut names: Vec<String> = std::fs::read_dir(spirv)
        .unwrap()
        .filter_map(|e| {
            let p = e.unwrap().path();
            (p.extension()? == "spv").then(|| p.file_stem().unwrap().to_string_lossy().into_owned())
        })
        .collect();
    names.sort();
    assert!(!names.is_empty(), "no shaders in {}", spirv.display());
    let mut all =
        String::from("#pragma once\n#include <cstddef>\n#include <cstdint>\n#include <span>\n\n");
    for name in &names {
        let bytes = std::fs::read(spirv.join(format!("{name}.spv"))).unwrap();
        assert!(
            bytes.len().is_multiple_of(4),
            "{name}.spv is not whole words"
        );
        let mut h = format!("const uint32_t {name}_spirv[] = {{\n");
        for (i, w) in bytes.chunks_exact(4).enumerate() {
            let v = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
            write!(h, "0x{v:08x},").unwrap();
            if i % 12 == 11 {
                h.push('\n');
            }
        }
        writeln!(
            h,
            "\n}};\nconst size_t {name}_spirv_sizeInBytes = {};",
            bytes.len()
        )
        .unwrap();
        std::fs::write(out.join(format!("{name}.h")), h).unwrap();
        writeln!(all, "#include \"{name}.h\"").unwrap();
    }
    std::fs::write(out.join("all.hpp"), all).unwrap();
}

fn cxx() -> cc::Build {
    let mut b = cc::Build::new();
    b.cpp(true)
        .std("c++23")
        .opt_level(3)
        .warnings(false)
        // Headers the sources take for granted, which some standard libraries do not pull in.
        .flag("-include")
        .flag("cstdint")
        .flag("-include")
        .flag("cstring")
        .flag("-include")
        .flag("memory")
        .flag("-include")
        .flag("utility")
        .flag("-ffp-contract=off");
    b
}

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../vendor");
    let iso = root.join("hearth-and-levy/engine");
    let treegen = root.join("hearth-and-levy/treegen");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap();

    shader_headers(&iso.join("spirv"), &out.join("shaders"));

    let mut files = Vec::new();
    sources(&treegen.join("src"), &mut files);
    let mut b = cxx();
    b.include(treegen.join("include"))
        .include(treegen.join("src"))
        .define("TG_BUILD", None)
        .files(&files)
        .compile("treegen");

    let mut files = Vec::new();
    sources(&iso.join("src"), &mut files);
    let mut b = cxx();
    b.include(iso.join("include"))
        .include(iso.join("src"))
        .include(root.join("vulkan-headers/include"))
        .include(out.join("shaders"))
        .define("ISO_BUILD", None)
        .define("VK_NO_PROTOTYPES", None);
    if target == "macos" {
        b.define("VK_USE_PLATFORM_METAL_EXT", None);
    }
    b.files(&files).compile("iso");

    match target.as_str() {
        "macos" => println!("cargo:rustc-link-lib=c++"),
        "linux" => {
            println!("cargo:rustc-link-lib=stdc++");
            println!("cargo:rustc-link-lib=dl");
            println!("cargo:rustc-link-lib=pthread");
        }
        _ => {}
    }
    println!("cargo:rerun-if-changed=../../vendor/hearth-and-levy");
}
