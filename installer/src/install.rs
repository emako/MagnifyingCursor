use crate::assets::FILES;
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPI_SETCURSORS, SPIF_SENDCHANGE, SystemParametersInfoW,
};
use winreg::{RegKey, enums::REG_CREATED_NEW_KEY, transaction::Transaction};

const CURSORS: &str = r"Control Panel\Cursors";
const BACKUP: &str = r"Software\macos-cursors";
const FOLDERS: [&str; 2] = ["windows", "windows-shadow"];
// Keep the INF installer and its scheme names independent.
const NAMES: [&str; 2] = [
    "macOS 27 (Cursor Studio)",
    "macOS 27 (Cursor Studio Shadow)",
];
const ROLES: [&str; 17] = [
    "Arrow",
    "Help",
    "AppStarting",
    "Wait",
    "Crosshair",
    "IBeam",
    "NWPen",
    "No",
    "SizeNS",
    "SizeWE",
    "SizeNWSE",
    "SizeNESW",
    "SizeAll",
    "UpArrow",
    "Hand",
    "Pin",
    "Person",
];

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Install(Option<usize>),
    Restore,
    Uninstall,
}

pub struct Setup {
    root: RegKey,
    dir: PathBuf,
    reload: fn() -> Result<()>,
}

fn optional<T>(value: io::Result<T>) -> io::Result<Option<T>> {
    match value {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn snapshot(from: &RegKey, to: &RegKey) -> Result<()> {
    for name in ROLES.into_iter().chain(["", "Scheme Source"]) {
        match optional(from.get_raw_value(name))? {
            Some(value) => to.set_raw_value(name, &value)?,
            None => {
                optional(to.delete_value(name))?;
            }
        }
    }
    Ok(())
}

impl Setup {
    pub fn user() -> Result<Self> {
        let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("Missing LOCALAPPDATA")?);
        ensure!(
            base.is_absolute() && !base.to_string_lossy().contains(','),
            "Invalid cursor scheme path"
        );
        Ok(Self {
            root: RegKey::predef(winreg::enums::HKEY_CURRENT_USER),
            dir: base.join("macos-cursors"),
            reload: || {
                // SPI_SETCURSORS takes no input pointer and reloads this user's pointers.
                if unsafe {
                    SystemParametersInfoW(SPI_SETCURSORS, 0, std::ptr::null_mut(), SPIF_SENDCHANGE)
                } == 0
                {
                    return Err(io::Error::last_os_error())
                        .context("Windows could not reload the pointers");
                }
                Ok(())
            },
        })
    }

    pub fn installed(&self) -> Result<bool> {
        let Some(key) = optional(self.root.open_subkey(BACKUP))? else {
            return Ok(false);
        };
        self.check_owner(&key)?;
        Ok(true)
    }

    fn check_owner(&self, key: &RegKey) -> Result<()> {
        ensure!(
            PathBuf::from(key.get_value::<String, _>("InstallDir")?) == self.dir,
            "The saved installation belongs to another directory"
        );
        Ok(())
    }

    pub fn active(&self) -> Option<usize> {
        let key = self.root.open_subkey(CURSORS).ok()?;
        let path = PathBuf::from(key.get_value::<String, _>("Arrow").ok()?);
        FOLDERS
            .iter()
            .position(|folder| path == self.dir.join(folder).join(FILES[0].path))
    }

    fn paths(&self, variant: usize) -> Vec<String> {
        let folder = self.dir.join(FOLDERS[variant]);
        FILES[..ROLES.len()]
            .iter()
            .map(|file| folder.join(file.path).display().to_string())
            .collect()
    }

    pub fn run(&self, action: Action) -> Result<()> {
        let tx = Transaction::new()?;
        let cursors = self.root.create_subkey_transacted(CURSORS, &tx)?.0;
        let schemes = cursors.create_subkey_transacted("Schemes", &tx)?.0;
        let (backup, disposition) = self.root.create_subkey_transacted(BACKUP, &tx)?;
        let first = disposition == REG_CREATED_NEW_KEY;
        if first {
            ensure!(
                matches!(action, Action::Install(_)),
                "No saved installation"
            );
            snapshot(&cursors, &backup)?;
            backup.set_value("InstallDir", &self.dir.as_os_str())?;
        } else {
            self.check_owner(&backup)?;
        }
        if action == Action::Restore {
            snapshot(&backup, &cursors)?;
            tx.commit()?;
            return (self.reload)();
        }
        // Never follow a junction out of the per-user installation during repair or removal.
        for folder in FOLDERS {
            use std::os::windows::fs::MetadataExt;
            let dir = self.dir.join(folder);
            for path in [&self.dir, &dir, &dir.join("extras")] {
                if let Some(meta) = optional(fs::symlink_metadata(path))? {
                    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
                    ensure!(
                        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
                        "Unexpected link at {}",
                        path.display()
                    );
                }
            }
        }
        let mut refresh = false;
        for (index, name) in NAMES.iter().enumerate() {
            let paths = self.paths(index);
            let expected = paths.join(",");
            let registered = optional(schemes.get_value::<String, _>(name))?;
            if let Action::Install(selected) = action {
                ensure!(
                    registered.is_none() || (!first && registered.as_ref() == Some(&expected)),
                    "Another scheme already uses the name {name}"
                );
                schemes.set_value(name, &expected)?;
                if selected == Some(index) {
                    cursors.set_value("", name)?;
                    cursors.set_value("Scheme Source", &1u32)?;
                    for (role, path) in ROLES.iter().zip(paths) {
                        cursors.set_value(role, &path)?;
                    }
                    refresh = true;
                }
            } else if registered.as_ref() == Some(&expected) {
                schemes.delete_value(name)?;
            }
        }
        if action == Action::Uninstall {
            // Leave a different scheme chosen in Mouse Properties alone.
            for role in ROLES {
                if let Some(path) = optional(cursors.get_value::<String, _>(role))?
                    && PathBuf::from(path.to_lowercase())
                        .starts_with(self.dir.to_string_lossy().to_lowercase())
                {
                    snapshot(&backup, &cursors)?;
                    refresh = true;
                    break;
                }
            }
        }

        let mut created = Vec::new();
        if first {
            fs::create_dir(&self.dir).context("Cannot create the installation directory")?;
        }
        let result = (|| -> Result<()> {
            if matches!(action, Action::Install(_)) {
                self.extract(&mut created)?;
            }
            tx.commit()?;
            Ok(())
        })();
        if let Err(error) = result {
            for path in created {
                let _ = fs::remove_file(path);
            }
            if first {
                self.remove_empty_dirs();
            }
            return Err(error);
        }
        if refresh {
            (self.reload)()?;
        }
        if action == Action::Uninstall {
            for (i, folder) in FOLDERS.iter().enumerate() {
                for file in FILES {
                    let path = self.dir.join(folder).join(file.path);
                    if optional(fs::read(&path))?.is_some_and(|data| data == file.bytes(i)) {
                        fs::remove_file(path)?;
                    }
                }
            }
            self.remove_empty_dirs();
            // Keep the backup until both the reload and file removal have succeeded.
            drop(backup);
            self.root.delete_subkey(BACKUP)?;
        }
        Ok(())
    }

    fn extract(&self, created: &mut Vec<PathBuf>) -> Result<()> {
        for (i, folder) in FOLDERS.iter().enumerate() {
            let dir = self.dir.join(folder);
            fs::create_dir_all(dir.join("extras"))?;
            for file in FILES {
                let path = dir.join(file.path);
                let bytes = file.bytes(i);
                if let Some(old) = optional(fs::read(&path))? {
                    ensure!(
                        old == bytes,
                        "A different cursor exists at {}",
                        path.display()
                    );
                } else {
                    let mut target = fs::File::create_new(&path)?;
                    created.push(path);
                    target.write_all(&bytes)?;
                }
            }
        }
        Ok(())
    }

    fn remove_empty_dirs(&self) {
        for folder in FOLDERS {
            let dir = self.dir.join(folder);
            let _ = fs::remove_dir(dir.join("extras"));
            let _ = fs::remove_dir(dir);
        }
        let _ = fs::remove_dir(&self.dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winreg::{HKCU, enums::REG_EXPAND_SZ, types::ToRegValue};

    fn isolated(test: impl FnOnce(&Setup, &RegKey) -> Result<()>) -> Result<()> {
        let temp = tempfile::tempdir()?;
        let key = format!(
            r"Software\CursorStudioTest-{}",
            temp.path().file_name().unwrap().to_string_lossy()
        );
        let (root, disposition) = HKCU.create_subkey(&key)?;
        assert_eq!(disposition, REG_CREATED_NEW_KEY);
        struct Cleanup(String);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                HKCU.delete_subkey_all(&self.0).unwrap();
            }
        }
        let _guard = Cleanup(key);
        let setup = Setup {
            root,
            dir: temp.path().join("光标 test"),
            reload: || Ok(()),
        };
        let cursors = setup.root.create_subkey(CURSORS)?.0;
        let mut arrow = r"%SystemRoot%\Cursors\aero_arrow.cur".to_reg_value();
        arrow.vtype = REG_EXPAND_SZ;
        cursors.set_raw_value("Arrow", &arrow)?;
        cursors.set_value("CursorBaseSize", &48u32)?;
        cursors
            .create_subkey("Schemes")?
            .0
            .set_value("macOS 27", &"INF")?;
        test(&setup, &cursors)
    }

    #[test]
    fn switch_restore_and_uninstall() -> Result<()> {
        isolated(|setup, key| {
            let original = key.get_raw_value("Arrow")?;
            setup.run(Action::Install(None))?;
            assert_eq!(key.get_raw_value("Arrow")?, original);
            assert!(setup.installed()?);
            for variant in 0..2 {
                setup.run(Action::Install(Some(variant)))?;
                assert_eq!(setup.active(), Some(variant));
                let scheme = key
                    .open_subkey("Schemes")?
                    .get_value::<String, _>(NAMES[variant])?;
                assert_eq!(scheme.split(',').count(), 17);
                for path in scheme.split(',') {
                    assert!(std::path::Path::new(path).exists());
                }
                for file in FILES {
                    use std::os::windows::ffi::OsStrExt;
                    use windows_sys::Win32::UI::WindowsAndMessaging::{
                        DestroyCursor, IMAGE_CURSOR, LR_LOADFROMFILE, LoadImageW,
                    };
                    let path = setup.dir.join(FOLDERS[variant]).join(file.path);
                    assert_eq!(fs::read(&path)?, file.bytes(variant));
                    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
                    unsafe {
                        let handle = LoadImageW(
                            std::ptr::null_mut(),
                            wide.as_ptr(),
                            IMAGE_CURSOR,
                            32,
                            32,
                            LR_LOADFROMFILE,
                        );
                        assert!(!handle.is_null(), "{}", path.display());
                        assert_ne!(DestroyCursor(handle), 0);
                    }
                }
            }
            setup.run(Action::Restore)?;
            assert_eq!(key.get_raw_value("Arrow")?, original);
            assert!(optional(key.get_raw_value("Help"))?.is_none());
            setup.run(Action::Install(Some(1)))?;
            setup.run(Action::Uninstall)?;
            assert_eq!(key.get_raw_value("Arrow")?, original);
            assert_eq!(key.get_value::<u32, _>("CursorBaseSize")?, 48);
            assert_eq!(
                key.open_subkey("Schemes")?
                    .get_value::<String, _>("macOS 27")?,
                "INF"
            );
            assert!(!setup.installed()? && !setup.dir.exists());
            Ok(())
        })
    }

    #[test]
    fn scheme_collision_preserves_both_names() -> Result<()> {
        isolated(|setup, key| {
            let schemes = key.open_subkey_with_flags("Schemes", winreg::enums::KEY_ALL_ACCESS)?;
            schemes.set_value(NAMES[1], &"another program")?;
            assert!(setup.run(Action::Install(Some(0))).is_err());
            assert!(!setup.installed()? && !setup.dir.exists());
            assert!(optional(schemes.get_raw_value(NAMES[0]))?.is_none());
            assert_eq!(schemes.get_value::<String, _>(NAMES[1])?, "another program");
            Ok(())
        })
    }

    #[test]
    fn failure_rolls_back_and_external_changes_survive() -> Result<()> {
        isolated(|setup, key| {
            let original = key.get_raw_value("Arrow")?;
            fs::create_dir(&setup.dir)?;
            fs::write(setup.dir.join("other.txt"), "unrelated")?;
            assert!(setup.run(Action::Install(Some(1))).is_err());
            assert!(!setup.installed()?);
            assert_eq!(key.get_raw_value("Arrow")?, original);
            assert!(optional(key.open_subkey("Schemes")?.get_raw_value(NAMES[0]))?.is_none());
            fs::remove_file(setup.dir.join("other.txt"))?;
            fs::remove_dir(&setup.dir)?;
            setup.run(Action::Install(None))?;
            key.set_value("Arrow", &"other.cur")?;
            let custom = setup.dir.join("windows/arrow.cur");
            fs::write(&custom, b"custom")?;
            setup.run(Action::Uninstall)?;
            assert_eq!(key.get_value::<String, _>("Arrow")?, "other.cur");
            assert_eq!(fs::read(custom)?, b"custom");
            Ok(())
        })
    }
}
