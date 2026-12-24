//! Where the app keeps its data and finds the engines it ships with.
//!
//! Data: Documents/CVBuilder for an installed app (the same folder the earlier versions used,
//! so applications and settings carry over). For development, CVB_ROOT names the repository
//! and data goes there instead. CVB_DATA, when set, names the data folder outright.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The repository, when running from a development build (CVB_ROOT).
pub fn dev_root() -> Option<PathBuf> {
    std::env::var_os("CVB_ROOT").map(PathBuf::from).filter(|p| p.is_dir())
}

/// The folder that holds material.json, settings.json, imports/ and jobs/.
pub fn data_root() -> PathBuf {
    if let Some(data) = std::env::var_os("CVB_DATA").map(PathBuf::from) {
        return data; // tests, or anyone who wants their data elsewhere
    }
    if let Some(root) = dev_root() {
        return root;
    }
    dirs::document_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Documents")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("CVBuilder")
}

pub fn jobs_root() -> PathBuf {
    data_root().join("jobs")
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// Folders an engine shipped with the app may be in: beside the program (Windows), in the
/// app bundle's Resources (macOS), or in vendor/ of the repository (development).
fn resource_dirs(name: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(exe) = exe_dir() {
        dirs.push(exe.join(name));
        dirs.push(exe.join("resources").join(name));
        dirs.push(exe.join("..").join("Resources").join(name));
        dirs.push(exe.join("..").join("Resources").join("resources").join(name));
    }
    if let Some(root) = dev_root() {
        dirs.push(root.join("vendor").join(name));
    }
    dirs
}

/// Tectonic, the LaTeX engine bundled with the app.
pub fn bundled_tectonic() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "tectonic.exe" } else { "tectonic" };
    resource_dirs("tectonic").into_iter().map(|d| d.join(exe)).find(|p| p.is_file())
}

/// The folder holding PDFium's library (pdfium.dll, libpdfium.dylib or libpdfium.so).
pub fn pdfium_dir() -> Option<PathBuf> {
    let lib = if cfg!(windows) {
        "pdfium.dll"
    } else if cfg!(target_os = "macos") {
        "libpdfium.dylib"
    } else {
        "libpdfium.so"
    };
    resource_dirs("pdfium")
        .into_iter()
        .flat_map(|d| [d.join("bin"), d.join("lib"), d])
        .find(|d| d.join(lib).is_file())
}

/// A program on PATH, also looking where macOS keeps TeX and Homebrew (an app opened from
/// Finder does not get the shell's PATH).
pub fn which(program: &str) -> Option<PathBuf> {
    let name = if cfg!(windows) { format!("{program}.exe") } else { program.to_string() };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if cfg!(target_os = "macos") {
        dirs.extend(["/Library/TeX/texbin", "/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    dirs.into_iter().map(|d| d.join(&name)).find(|p| p.is_file())
}

/// `path` if nothing has that name, else name_1.ext, name_2.ext ...
pub fn free_name(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (1..).map(|n| path.with_file_name(format!("{stem}_{n}{ext}"))).find(|p| !p.exists()).unwrap()
}

/// Stop a console window flashing up when a program is run on Windows.
pub fn no_window(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Open a file or folder with the system's default app.
pub fn open_path(path: &Path) {
    let result = if cfg!(windows) {
        no_window(Command::new("explorer").arg(path)).spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg(path).spawn()
    } else {
        Command::new("xdg-open").arg(path).spawn()
    };
    if let Err(e) = result {
        eprintln!("could not open {}: {e}", path.display());
    }
}
