use std::{
    env,
    error::Error,
    path::{Path, PathBuf},
};

fn main() -> Result<(), Box<dyn Error>> {
    if !Path::new("bloaty").exists() {
        return Err(
            "bloaty was not included as a submodule!\nhelp: try running `git submodule update --init --recursive`".to_owned().into()
        );
    }

    println!("cargo:rerun-if-changed=src/ffi.rs");
    println!("cargo:rerun-if-changed=src/bloaty.hpp");
    println!("cargo:rerun-if-changed=src/bloaty.cpp");
    let base_out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let bindings = bindgen::Builder::default()
        .header("src/bloaty.hpp")
        .clang_args(["-x", "c++"])
        .clang_arg("-std=c++17")
        .generate_comments(false)
        .generate_cstr(true)
        .formatter(bindgen::Formatter::None)
        .wrap_unsafe_ops(true)
        // Tell cargo to invalidate the built crate whenever any of the
        // included header files changed (but not ones we generate!)
        .parse_callbacks(Box::new(ProtocCallbacks::new()))
        .enable_cxx_namespaces()
        .allowlist_function("run_bloaty")
        .allowlist_function("register_callback")
        // See https://github.com/rust-lang/rust-bindgen/issues/2931
        // bindgen generates "tests" that will cause compile errors if the environment doesn't match, in this case due to type size missmatches
        // Shows up as "attempt to compute `8_usize - 32_usize`, which would overflow"
        .layout_tests(false)
        .generate()
        .expect("Unable to generate bindings");
    let mut out_bindings = Vec::new();
    bindings
        .write(Box::new(std::io::Cursor::new(&mut out_bindings)))
        .map_err(|e| format!("couldn't generate bindings: {e}"))?;
    let out_bindings = String::from_utf8(out_bindings).expect("bindings should be valid UTF-8");

    std::fs::write(base_out.join("basic_bindings.rs"), &out_bindings)
        .map_err(|e| format!("couldn't write bindings: {e}"))?;

    // Don't run a cmake build when we're building docs
    if env::var("DOCS_RS").is_ok() {
        return Ok(());
    }

    let protoc_bin_folder = cmake::Config::new("bloaty/third_party/protobuf/cmake")
        .configure_arg("-Dprotobuf_BUILD_TESTS=OFF")
        .configure_arg("-Dprotobuf_WITH_ZLIB_DEFAULT=OFF")
        .out_dir(base_out.join("protoc"))
        .build();
    let pout = base_out.join("protoc_out");
    let pout_src = pout.join("bloaty/src");
    build_protoc(protoc_bin_folder.join("bin/protoc"), &pout)?;

    #[cfg(target_os = "macos")]
    let capstone_include = "/opt/homebrew/opt/capstone/include";
    #[cfg(target_os = "macos")]
    let zlib_include = "/opt/homebrew/opt/zlib/lib";

    let mut p = cmake::Config::new("bloaty");
    let p = p
        .configure_arg("-DBLOATY_PREFER_SYSTEM_PROTOBUF=NO")
        .configure_arg("-DBLOATY_PREFER_SYSTEM_RE2=NO")
        .configure_arg("-DBLOATY_ENABLE_RE2=YES")
        .profile("RelWithDebInfo")
        .out_dir(base_out.join("raw"));

    #[cfg(target_os = "macos")]
    let p = p
        .configure_arg("-DBLOATY_PREFER_SYSTEM_CAPSTONE=NO")
        .cxxflag(&format!("-isystem {capstone_include}"))
        .build();

    #[cfg(not(target_os = "macos"))]
    let p = p.build();

    println!(
        "cargo:rustc-link-search=native={}",
        p.join("build").display()
    );
    println!("cargo:rustc-link-lib=static=libbloaty");
    println!(
        "cargo:rustc-link-search=native={}",
        p.join("build/third_party/protobuf/cmake").display()
    );
    println!("cargo:rustc-link-lib=static=protobuf"); // protobufd if above profile is Debug
    println!(
        "cargo:rustc-link-search=native={}",
        p.join("build/third_party/capstone").display()
    );
    println!("cargo:rustc-link-lib=static=capstone");
    println!(
        "cargo:rustc-link-search=native={}",
        p.join("build/third_party/re2").display()
    );
    println!("cargo:rustc-link-lib=static=re2");
    let zlib = pkg_config::Config::new().statik(true).probe("zlib")?;
    for zlib_link_path in zlib.link_paths {
        println!(
            "cargo:rustc-link-search=native={}",
            zlib_link_path.display()
        );
    }
    #[cfg(target_os = "macos")]
    println!("cargo:rustc-link-search=native={zlib_include}");
    println!("cargo:rustc-link-lib=static=z");

    let mut build = cc::Build::new();
    build
        .file("src/bloaty.cpp")
        .cpp(true)
        .flag("-Wno-unused-parameter")
        .flag("-Wno-sign-compare")
        .include("bloaty/src")
        .include("bloaty/third_party/")
        .include("bloaty/third_party/abseil-cpp")
        .include("bloaty/third_party/protobuf/src")
        .include(pout_src);
    #[cfg(target_os = "macos")]
    build.include(capstone_include);

    if build.get_compiler().is_like_msvc() {
        build.flag("/std:c++17");
    } else {
        build.flag("-std=c++17");
    }
    build.compile("bloaty-wrapper");
    Ok(())
}

fn build_protoc(protoc_path: PathBuf, pout: &Path) -> Result<(), Box<dyn Error>> {
    let protoc_in = Path::new("bloaty/src/bloaty.proto");
    std::fs::create_dir_all(pout).map_err(|e| format!("could not create output directory: {e}"))?;
    let stat = std::process::Command::new(protoc_path)
        .arg(protoc_in)
        .arg("--cpp_out")
        .arg(pout)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| format!("couldn't run protoc: {e}"))?;
    if !stat.success() {
        return Err("protoc didn't exit successfully".to_owned().into());
    }
    Ok(())
}

#[derive(Debug)]
struct ProtocCallbacks {
    out_dir: String,
}

impl ProtocCallbacks {
    fn new() -> Self {
        Self {
            out_dir: std::env::var("OUT_DIR").unwrap(),
        }
    }
}

impl bindgen::callbacks::ParseCallbacks for ProtocCallbacks {
    fn include_file(&self, filename: &str) {
        if filename.starts_with(&self.out_dir) {
            return;
        }
        println!("cargo:rerun-if-changed={filename}");
    }
}
