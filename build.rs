use std::{env, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=src/deformer/metal.mm");
    if env::var("TARGET").unwrap() != "aarch64-apple-darwin" {
        return;
    }
    let obj = format!("{}/metal.o", env::var("OUT_DIR").unwrap());
    assert!(
        Command::new("xcrun")
            .args([
                "clang++",
                "-arch",
                "arm64",
                "-std=c++17",
                "-fobjc-arc",
                "-O3",
                "-mmacosx-version-min=13.3",
                "-c",
                "src/deformer/metal.mm",
                "-o",
                &obj
            ])
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-arg-bin=musicus-deformer={obj}");
    for lib in [
        "Foundation",
        "Metal",
        "MetalPerformanceShaders",
        "MetalPerformanceShadersGraph",
    ] {
        println!("cargo:rustc-link-arg-bin=musicus-deformer=-Wl,-framework,{lib}");
    }
    println!("cargo:rustc-link-arg-bin=musicus-deformer=-lc++");
}
