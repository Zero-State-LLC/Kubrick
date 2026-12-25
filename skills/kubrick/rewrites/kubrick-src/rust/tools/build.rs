use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=jpeg_webp.c");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let obj = out.join("jpeg_webp.o");
    let lib = out.join("libkubrick_jpeg_webp.a");
    let status = Command::new("gcc")
        .args(["-c", "-fPIC", "jpeg_webp.c", "-o"])
        .arg(&obj)
        .status()
        .expect("gcc");
    if !status.success() {
        panic!("failed to compile jpeg_webp.c");
    }
    let archive = Command::new("ar").args(["crus"]).arg(&lib).arg(&obj).status().expect("ar");
    if !archive.success() {
        panic!("failed to archive jpeg_webp.o");
    }
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=kubrick_jpeg_webp");
    println!("cargo:rustc-link-lib=jpeg");
    println!("cargo:rustc-link-lib=webp");
    let torch = Command::new("python3")
        .args(["-c", "import pathlib, torch; print(pathlib.Path(torch.__file__).resolve().parent)"])
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|text| PathBuf::from(text.trim()))
        .unwrap_or_else(|| PathBuf::from("/home/ubuntu/.local/lib/python3.12/site-packages/torch"));
    if torch.join("lib/libtorch.so").is_file() {
        println!("cargo:rerun-if-changed=torch_resize.cpp");
        println!("cargo:rerun-if-changed=dinov2_torch.cpp");
        let obj = out.join("torch_resize.o");
        let status = Command::new("g++")
            .args(["-c", "-fPIC", "-std=c++20", "torch_resize.cpp", "-o"])
            .arg(&obj)
            .arg("-I")
            .arg(torch.join("include"))
            .arg("-I")
            .arg(torch.join("include/torch/csrc/api/include"))
            .status()
            .expect("g++");
        if !status.success() {
            panic!("failed to compile torch_resize.cpp");
        }
        let lib = out.join("libkubrick_torch_resize.a");
        let archive = Command::new("ar").args(["crus"]).arg(&lib).arg(&obj).status().expect("ar");
        if !archive.success() {
            panic!("failed to archive torch_resize.o");
        }
        let dino_obj = out.join("dinov2_torch.o");
        let dino_status = Command::new("g++")
            .args(["-c", "-fPIC", "-std=c++20", "dinov2_torch.cpp", "-o"])
            .arg(&dino_obj)
            .arg("-I")
            .arg(torch.join("include"))
            .arg("-I")
            .arg(torch.join("include/torch/csrc/api/include"))
            .status()
            .expect("g++");
        if !dino_status.success() {
            panic!("failed to compile dinov2_torch.cpp");
        }
        let dino_lib = out.join("libkubrick_dinov2_torch.a");
        let dino_archive = Command::new("ar").args(["crus"]).arg(&dino_lib).arg(&dino_obj).status().expect("ar");
        if !dino_archive.success() {
            panic!("failed to archive dinov2_torch.o");
        }
        println!("cargo:rustc-link-lib=static=kubrick_torch_resize");
        println!("cargo:rustc-link-lib=static=kubrick_dinov2_torch");
        println!("cargo:rustc-link-search=native={}", torch.join("lib").display());
        println!("cargo:rustc-link-lib=torch");
        println!("cargo:rustc-link-lib=torch_cpu");
        println!("cargo:rustc-link-lib=c10");
        println!("cargo:rustc-link-search=native=/usr/lib/gcc/x86_64-linux-gnu/13");
        println!("cargo:rustc-link-lib=stdc++");
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", torch.join("lib").display());
    }
}
