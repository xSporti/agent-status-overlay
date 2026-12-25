//! The start menu entry of the overlay.

use crate::language::tr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn start_menu() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
        .join(r"Microsoft\Windows\Start Menu\Programs\agent-status.lnk")
}

/// Writes the icon file and a shortcut to `exe`, replacing an older one.
pub fn create(link: &Path, exe: &Path, icon: &Path) -> io::Result<()> {
    if let Some(folder) = icon.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(icon, crate::icon::file())?;
    // Shortcuts need COM. PowerShell brings it along, and the paths travel as environment
    // variables, so no character in them can be read as code.
    const SCRIPT: &str = "$ErrorActionPreference = 'Stop'
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut($env:AGENT_STATUS_LINK)
        $link.TargetPath = $env:AGENT_STATUS_EXE
        $link.WorkingDirectory = Split-Path -LiteralPath $env:AGENT_STATUS_EXE
        $link.IconLocation = $env:AGENT_STATUS_ICON + ',0'
        $link.Description = $env:AGENT_STATUS_TEXT
        $link.Save()";
    // The full path, because a bare name would first be looked up beside our own program,
    // for example in the downloads folder.
    let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()));
    let output = Command::new(system.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("AGENT_STATUS_LINK", link)
        .env("AGENT_STATUS_EXE", exe)
        .env("AGENT_STATUS_ICON", icon)
        .env("AGENT_STATUS_TEXT", tr("Status und Freigaben für Claude-Sitzungen", "Status and approvals for Claude sessions"))
        .output()?;
    if output.status.success() && link.exists() {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "{}: {}",
        tr("Verknüpfung nicht angelegt", "Shortcut not created"),
        String::from_utf8_lossy(&output.stderr).trim()
    )))
}

/// Removes shortcut and icon file. Returns whether there was a shortcut.
pub fn remove(link: &Path, icon: &Path) -> io::Result<bool> {
    let delete = |path: &Path| match std::fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    };
    delete(icon)?;
    delete(link)
}
