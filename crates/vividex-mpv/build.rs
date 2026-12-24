fn main() {
    // Allow explicit libmpv library directory on Windows (e.g. from mpv-winbuild-cmake dev package)
    println!("cargo:rerun-if-env-changed=MPV_LIB_DIR");
    if let Ok(dir) = std::env::var("MPV_LIB_DIR") {
        println!("cargo:rustc-link-search=native={}", dir);
        println!("cargo:rustc-link-lib=mpv");
        return;
    }

    // Probe libmpv via pkg-config, or fall back to standard dynamic link
    if let Err(e) = pkg_config::Config::new().atleast_version("2.0.0").probe("mpv") {
        eprintln!("cargo:warning=pkg-config failed to find mpv ({}). Falling back to direct link.", e);
        println!("cargo:rustc-link-lib=mpv");
    }
}
