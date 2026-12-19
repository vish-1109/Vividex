fn main() {
    // Probe libmpv via pkg-config, or fall back to standard dynamic link
    if let Err(e) = pkg_config::Config::new().atleast_version("2.0.0").probe("mpv") {
        eprintln!("cargo:warning=pkg-config failed to find mpv ({}). Falling back to direct link.", e);
        println!("cargo:rustc-link-lib=mpv");
    }
}
