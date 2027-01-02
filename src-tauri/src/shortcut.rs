//! Keeps the "M Trans" entry in the Start menu. The installer does not put it
//! back on updates once it is gone, and without it Start search finds nothing.

use std::path::{Path, PathBuf};
use windows::core::{Interface, HSTRING};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

const NAME: &str = "M Trans.lnk";

pub fn ensure() {
    std::thread::spawn(|| {
        let Ok(exe) = std::env::current_exe() else { return };
        let Some(dir) = exe.parent().map(Path::to_path_buf) else { return };
        // installed copies only
        if !dir.join("uninstall.exe").exists() {
            return;
        }
        let menus: Vec<PathBuf> = ["APPDATA", "ProgramData"]
            .iter()
            .filter_map(std::env::var_os)
            .map(|p| PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs"))
            .collect();
        if menus.is_empty() || menus.iter().any(|m| has(m)) {
            return;
        }
        let _ = std::fs::create_dir_all(&menus[0]);
        let _ = create(&exe, &dir, &menus[0].join(NAME));
    });
}

fn has(menu: &Path) -> bool {
    menu.join(NAME).exists()
        || std::fs::read_dir(menu)
            .map(|d| d.flatten().any(|e| e.path().join(NAME).exists()))
            .unwrap_or(false)
}

fn create(exe: &Path, dir: &Path, link: &Path) -> windows::core::Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let made = (|| {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(&HSTRING::from(exe))?;
            l.SetWorkingDirectory(&HSTRING::from(dir))?;
            l.cast::<IPersistFile>()?.Save(&HSTRING::from(link), true)
        })();
        CoUninitialize();
        made
    }
}
