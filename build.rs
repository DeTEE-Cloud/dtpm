fn main() {
    let target = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    dbg!(&target);

    let dcap_lib_path = match target.as_str() {
        "musl" => "/opt/occlum/toolchains/dcap_lib/musl",
        _ => "/opt/occlum/toolchains/dcap_lib/glibc", // gnu, msvc, sgx...
    };

    // Cargo will look for `libocclum_dcap.a`
    println!("cargo:rustc-link-search={}", dcap_lib_path);
    println!("cargo:rustc-link-lib=occlum_dcap");
    // println!("cargo:rustc-link-lib=static:+whole-archive=occlum_dcap");

    /*
    // ---occlum_utils---
    //  sealing requires some dcap functions
    #[cfg(feature = "util")]
    {
        let util_lib_path = match target.as_str() {
            "musl" => "/opt/occlum/toolchains/utils_lib/musl",
            _ => "/opt/occlum/toolchains/utils_lib/glibc", // gnu, msvc, sgx...
        };

        println!("cargo:rustc-link-search={}", util_lib_path);
        println!("cargo:rustc-link-lib=occlum_utils");
    }
     */
}
