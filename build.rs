use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "src/interview/address.rs"]
mod address;

fn main() {
    // The service that this build is for, if any: see `service`. Another address
    // isn't taken for "none", as the App would then ask for a key.
    println!("cargo:rerun-if-env-changed=OPENWHY_API");
    // `cfg(service)`: which of the two builds it is, for checks of only one of them.
    println!("cargo:rustc-check-cfg=cfg(service)");
    if let Some(url) = std::env::var_os("OPENWHY_API") {
        let debug = std::env::var("PROFILE").is_ok_and(|p| p == "debug");
        let url = url.into_string().expect("OPENWHY_API is text");
        if let Err(why) = address::checked(&url, debug) {
            panic!("OPENWHY_API can't be used: {why}");
        }
        println!("cargo:rustc-cfg=service");
    }
    // Embed Info.plist into the Mach-O so TCC finds usage strings and a stable
    // bundle identifier even when the binary runs outside an .app bundle.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let plist = root.join("support/Info.plist");
    println!("cargo:rerun-if-changed={}", plist.display());
    println!(
        "cargo:rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{}",
        plist.display()
    );
    // The transcriber is Swift (see its first lines). scripts/build-app.sh
    // finds it next to the program.
    let sources = ["helper/transcriber.swift", "helper/voice.swift"].map(|s| root.join(s));
    for s in &sources {
        println!("cargo:rerun-if-changed={}", s.display());
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("openwhy-transcriber");
    let ok = Command::new("xcrun")
        .args(["swiftc", "-O", "-parse-as-library", "-target", "arm64-apple-macosx26.0", "-o"])
        .arg(&out)
        .args(&sources)
        .status()
        .expect("swiftc, from the Xcode Command Line Tools");
    assert!(ok.success(), "the programs in helper/ don't compile");
    println!("cargo:rustc-env=OPENWHY_TRANSCRIBER={}", out.display());
    // OUT_DIR is somewhere in target/PROFILE/build.
    let build = out.ancestors().find(|p| p.file_name().is_some_and(|n| n == "build")).expect("a build folder");
    let beside = build.with_file_name("openwhy-transcriber");
    std::fs::copy(&out, beside).expect("copy the transcriber");
}
