//! Builds the QML module `Hyperbox.Ui`. Every `.qml` file under `qml/` registers itself: a file that
//! starts with `pragma Singleton` becomes a singleton. Shaders in `shaders/` compile with qsb and sit
//! next to the QML that uses them, under `qml/foundation/shaders/`.

use std::path::{Path, PathBuf};
use std::process::Command;

use cxx_qt_build::{CxxQtBuilder, QResource, QResources, QmlFile, QmlModule};
use qt_build_utils::QResourceFile;

fn main() {
    println!("cargo::rerun-if-changed=qml");
    println!("cargo::rerun-if-changed=shaders");
    println!("cargo::rerun-if-changed=fonts");
    println!("cargo::rerun-if-changed=images");
    println!("cargo::rerun-if-changed=cpp");

    // macOS has no ICU headers or linkable ICU: Homebrew's icu4c is keg-only, so name its paths,
    // and link it statically, so the app bundle carries no ICU dylibs. Apple's linker takes a
    // dylib before an archive of the same name, so the archives get a folder of their own.
    let icu = (std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos")).then(icu_prefix);
    if let Some(icu) = &icu {
        let archives =
            PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("icu-static");
        std::fs::create_dir_all(&archives).expect("make the ICU archive folder");
        for lib in ["icui18n", "icuuc", "icudata"] {
            let name = format!("lib{lib}.a");
            let link = archives.join(&name);
            if !link.exists() {
                std::os::unix::fs::symlink(icu.join("lib").join(&name), &link)
                    .expect("link the ICU archive");
            }
            println!("cargo::rustc-link-lib=static={lib}");
        }
        println!("cargo::rustc-link-search=native={}", archives.display());
    } else if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // The system's ICU (icu.dll, Windows 10 1903 and later), through the Windows SDK.
        println!("cargo::rustc-link-lib=icu");
    } else {
        println!("cargo::rustc-link-lib=icui18n");
        println!("cargo::rustc-link-lib=icuuc");
    }

    let mut module = QmlModule::new("Hyperbox.Ui");
    for path in qml_files(Path::new("qml")) {
        let singleton =
            std::fs::read_to_string(&path).is_ok_and(|text| text.contains("pragma Singleton"));
        module = module.qml_file(QmlFile::from(path).singleton(singleton));
    }

    // SAFETY: only adds an include path for this crate's own header.
    unsafe {
        CxxQtBuilder::new_qml_module(module)
            .qt_module("Quick")
            .file("src/fonts.rs")
            .file("src/keymap.rs")
            .cpp_file("cpp/fonts.cpp")
            .cpp_files(["cpp/calendargridlines.h", "cpp/calendargridlines.cpp"])
            .cpp_files(["cpp/fontcatalog.h", "cpp/fontcatalog.cpp"])
            .cpp_files(["cpp/gestures.h", "cpp/gestures.cpp"])
            .cpp_files(["cpp/graphics.h", "cpp/graphics.cpp"])
            .cpp_files(["cpp/gesturesink.h", "cpp/gesturesink.cpp"])
            .cpp_files(["cpp/keylabel.h", "cpp/keylabel.cpp"])
            .cpp_files(["cpp/relativetime.h", "cpp/relativetime.cpp"])
            .cpp_files(["cpp/richtextformatter.h", "cpp/richtextformatter.cpp"])
            .cpp_files(["cpp/wheelsource.h", "cpp/wheelsource.cpp"])
            .cpp_files(["cpp/windowcorners.h", "cpp/windowcorners.cpp"])
            .cpp_files(["cpp/windowexposure.h", "cpp/windowexposure.cpp"])
            .cc_builder(|cc| {
                // Avoid a temporary assembly file for each generated QML source.
                cc.flag_if_supported("-pipe");
                cc.include("cpp");
                if let Some(icu) = &icu {
                    cc.include(icu.join("include"));
                }
            })
            .qrc_resources(
                QResources::new()
                    .resource(compiled_shaders())
                    .resource(fonts())
                    .resource(images()),
            )
            .build()
            .export();
    }
}

/// Every `.qml` file under `dir`, sorted, so the build is the same on every machine.
fn qml_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.expect("readable directory entry").path();
        if path.is_dir() {
            files.extend(qml_files(&path));
        } else if path.extension().is_some_and(|ext| ext == "qml") {
            files.push(path);
        }
    }
    files.sort();
    files
}

/// Compiles each shader in `shaders/` with qsb into OUT_DIR, as the resource
/// `qml/foundation/shaders/<name>.qsb`.
fn compiled_shaders() -> QResource {
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    let qsb = qt_tool("qsb");
    let mut resource = QResource::new();
    for entry in std::fs::read_dir("shaders").expect("shaders/ exists") {
        let src = entry.expect("readable directory entry").path();
        let name = src
            .file_name()
            .expect("a file name")
            .to_string_lossy()
            .into_owned();
        let dst = out.join(format!("{name}.qsb"));
        // qsb writes to a scratch file; `dst` is replaced only when the bytes differ. A fresh
        // mtime on `dst` (an rcc input) made cargo rerun this script, and rebuild hyperbox-ui and
        // the app, on every build.
        let fresh = out.join(format!("{name}.qsb.new"));
        // A material's vertex shader needs the variant that the scene graph batches with.
        let batchable = src.extension().is_some_and(|ext| ext == "vert");
        let status = Command::new(&qsb)
            .args(batchable.then_some("-b"))
            .args([
                "--glsl",
                "100 es,120,150",
                "--hlsl",
                "50",
                "--msl",
                "12",
                "-o",
            ])
            .arg(&fresh)
            .arg(&src)
            .status()
            .unwrap_or_else(|e| {
                panic!(
                    "cannot run {}: {e} (install qt6-shadertools)",
                    qsb.display()
                )
            });
        assert!(status.success(), "qsb failed on {}", src.display());
        if std::fs::read(&dst).ok() == std::fs::read(&fresh).ok() {
            std::fs::remove_file(&fresh).expect("remove the unchanged qsb output");
        } else {
            std::fs::rename(&fresh, &dst).expect("replace the qsb output");
        }
        resource = resource
            .file(QResourceFile::new(&dst).alias(format!("qml/foundation/shaders/{name}.qsb")));
    }
    resource
}

/// The bundled images (`images/*.png`, such as the brand icon at 1x and @2x), as the resources
/// `qml/images/<name>`: QML under `qml/<folder>/` loads them as `../images/<name>`.
fn images() -> QResource {
    let mut files: Vec<PathBuf> = std::fs::read_dir("images")
        .expect("images/ exists")
        .map(|e| e.expect("readable directory entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    files.sort();
    files.into_iter().fold(QResource::new(), |resource, path| {
        let name = path
            .file_name()
            .expect("a file name")
            .to_string_lossy()
            .into_owned();
        resource.file(QResourceFile::new(&path).alias(format!("qml/images/{name}")))
    })
}

/// The bundled fonts (`fonts/*.ttf`), as the resources `fonts/<name>`.
fn fonts() -> QResource {
    let mut files: Vec<PathBuf> = std::fs::read_dir("fonts")
        .expect("fonts/ exists")
        .map(|e| e.expect("readable directory entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "ttf"))
        .collect();
    files.sort();
    files.into_iter().fold(QResource::new(), |resource, path| {
        let name = path
            .file_name()
            .expect("a file name")
            .to_string_lossy()
            .into_owned();
        resource.file(QResourceFile::new(&path).alias(format!("fonts/{name}")))
    })
}

/// Where ICU is on macOS: `ICU_ROOT`, else Homebrew's `icu4c` keg.
fn icu_prefix() -> PathBuf {
    println!("cargo::rerun-if-env-changed=ICU_ROOT");
    if let Some(root) = std::env::var_os("ICU_ROOT").filter(|r| !r.is_empty()) {
        return PathBuf::from(root);
    }
    let out = Command::new("brew")
        .args(["--prefix", "icu4c"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .unwrap_or_else(|| panic!("ICU not found: set ICU_ROOT or `brew install icu4c`"));
    PathBuf::from(String::from_utf8_lossy(&out.stdout).trim())
}

/// A Qt host tool from the Qt that qmake reports (QMAKE, else qmake6, else qmake).
fn qt_tool(name: &str) -> PathBuf {
    let qmake = std::env::var("QMAKE").ok();
    let candidates = qmake
        .as_deref()
        .map_or(vec!["qmake6", "qmake"], |q| vec![q]);
    for qmake in candidates {
        if let Ok(out) = Command::new(qmake)
            .args(["-query", "QT_HOST_BINS"])
            .output()
            && out.status.success()
        {
            return Path::new(String::from_utf8_lossy(&out.stdout).trim()).join(name);
        }
    }
    PathBuf::from(name)
}
