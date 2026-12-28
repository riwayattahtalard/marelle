//! Choosing Marelle as the home app, and going back.

use std::path::{Path, PathBuf};

use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{s, w};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

use crate::Error;
use crate::files::{self, APPLICATION, BEFORE, PROGRAM, PUBLISHER, TARGET};
use crate::{developer_mode, package};

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\GamingConfiguration";
const VALUE: &str = "GamingHomeApp";

/// This Windows has the Xbox mode, on this PC.
pub fn supported() -> bool {
    // SAFETY: the function takes nothing and gives a BOOL; Windows without
    // it has no such library.
    unsafe {
        let Ok(library) = LoadLibraryW(w!("api-ms-win-gaming-experience-l1-1-0.dll")) else {
            return false;
        };
        let Some(asked) = GetProcAddress(library, s!("IsGamingFullScreenExperienceSupported"))
        else {
            return false;
        };
        let asked: unsafe extern "system" fn() -> i32 = std::mem::transmute(asked);
        asked() != 0
    }
}

/// This user's `GamingHomeApp`; without one, Windows uses the PC's.
fn chosen() -> Option<String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(KEY)
        .and_then(|key| key.get_value(VALUE))
        .ok()
}

fn choose(app: Option<&str>) -> std::io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(KEY)?;
    match app {
        Some(app) => key.set_value(VALUE, &app),
        None => match key.delete_value(VALUE) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        },
    }
}

/// Marelle's package for this user.
pub struct HomeApp {
    folder: PathBuf,
    family: String,
}

impl HomeApp {
    pub fn here() -> Option<Self> {
        let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Marelle Home");
        let family = package::family(&files::package_name(&folder.to_string_lossy()), PUBLISHER)?;
        Some(HomeApp { folder, family })
    }

    fn app(&self) -> String {
        format!("{}!{APPLICATION}", self.family)
    }

    pub fn is_chosen(&self) -> bool {
        chosen().is_some_and(|app| app == self.app())
    }

    /// Registers the package, then chooses it. `program` is this crate's,
    /// beside Marelle's (`marelle`). The administrator's prompt may show.
    pub fn choose(&self, program: &Path, marelle: &Path, logo: &[u8]) -> Result<(), Error> {
        package::enter();
        self.write(program, marelle, logo)
            .map_err(|error| Error::Files(error.to_string()))?;
        let manifest = self.folder.join(files::MANIFEST);
        developer_mode::during(program, || {
            package::register(&manifest, &self.folder).map_err(Error::Windows)
        })?;
        choose(Some(&self.app())).map_err(|error| Error::Files(error.to_string()))
    }

    fn write(&self, program: &Path, marelle: &Path, logo: &[u8]) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.folder)?;
        if !self.is_chosen() {
            std::fs::write(self.folder.join(BEFORE), chosen().unwrap_or_default())?;
        }
        std::fs::copy(program, self.folder.join(PROGRAM))?;
        // the C++ runtime Marelle has beside it: Windows may not have one
        let runtime = "vcruntime140.dll";
        if let Some(beside) = program.parent().map(|folder| folder.join(runtime))
            && beside.is_file()
        {
            std::fs::copy(beside, self.folder.join(runtime))?;
        }
        let name = files::package_name(&self.folder.to_string_lossy());
        std::fs::write(self.folder.join(files::MANIFEST), files::manifest(&name))?;
        std::fs::write(self.folder.join(files::CAPABILITY), files::CAPABILITY_TEXT)?;
        std::fs::write(self.folder.join(files::LOGO), logo)?;
        std::fs::write(self.folder.join(TARGET), &*marelle.to_string_lossy())
    }

    /// The home app before Marelle is chosen again, and the package goes.
    /// Nothing changes for a user who chose another one since.
    pub fn leave(&self) -> Result<(), Error> {
        self.give_back()
            .map_err(|error| Error::Files(error.to_string()))?;
        package::enter();
        if package::is_registered(&self.family) {
            package::remove(&self.family).map_err(Error::Windows)?;
        }
        match std::fs::remove_dir_all(&self.folder) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(Error::Files(error.to_string()))
            }
            _ => Ok(()),
        }
    }

    /// The home app before Marelle, `None` for Windows' own.
    pub(crate) fn before(&self) -> Option<String> {
        let before = std::fs::read_to_string(self.folder.join(BEFORE)).ok()?;
        let before = before.trim();
        (!before.is_empty() && before != self.app()).then(|| before.to_string())
    }

    pub(crate) fn give_back(&self) -> std::io::Result<()> {
        if self.is_chosen() {
            choose(self.before().as_deref())?;
        }
        Ok(())
    }

    pub(crate) fn is_written(&self) -> bool {
        self.folder.join(TARGET).is_file()
    }

    /// Where Marelle is, when it is still there.
    pub(crate) fn marelle(&self) -> Option<PathBuf> {
        let path = std::fs::read_to_string(self.folder.join(TARGET)).ok()?;
        Some(PathBuf::from(path.trim())).filter(|path| path.is_file())
    }
}
