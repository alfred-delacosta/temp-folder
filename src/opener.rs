use std::path::Path;
use std::process::Command;

pub trait Opener: Send + Sync {
    fn open_file(&self, path: &Path) -> Result<(), String>;
    fn reveal_file(&self, path: &Path) -> Result<(), String>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct OsOpener;

impl Opener for OsOpener {
    fn open_file(&self, path: &Path) -> Result<(), String> {
        #[cfg(windows)]
        {
            windows_open(path)
        }
        #[cfg(not(windows))]
        {
            linux_open(path)
        }
    }

    fn reveal_file(&self, path: &Path) -> Result<(), String> {
        #[cfg(windows)]
        {
            windows_reveal(path)
        }
        #[cfg(not(windows))]
        {
            let parent = path
                .parent()
                .ok_or_else(|| "file has no parent folder".to_string())?;
            linux_open(parent)
        }
    }
}

#[cfg(windows)]
fn windows_open(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::PCWSTR;

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    let operation: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(operation.as_ptr()),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as usize <= 32 {
        return Err(format!("could not open {}", path.display()));
    }
    Ok(())
}

#[cfg(windows)]
fn windows_reveal(path: &Path) -> Result<(), String> {
    let argument = format!("/select,{}", path.display());
    Command::new("explorer")
        .arg(argument)
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("could not open File Explorer: {err}"))
}

#[cfg(not(windows))]
fn linux_open(path: &Path) -> Result<(), String> {
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return Err("no desktop session is available to open this file".into());
    }
    Command::new("xdg-open")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("could not open {}: {err}", path.display()))
}
