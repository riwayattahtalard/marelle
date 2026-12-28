//! Windows' packages: registering, looking for and removing ours.

use std::path::Path;

use windows::Foundation::Uri;
use windows::Management::Deployment::{PackageManager, RegisterPackageOptions};
use windows::Win32::Foundation::WIN32_ERROR;
use windows::Win32::Storage::Packaging::Appx::{PACKAGE_ID, PackageFamilyNameFromId};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::{HSTRING, PCWSTR, PWSTR, Result};

/// This thread may use Windows' runtime; it already may on a second call.
pub fn enter() {
    // SAFETY: only this thread's own state.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
}

/// `<name>_<the publisher's 13 signs>`.
pub fn family(name: &str, publisher: &str) -> Option<String> {
    let (name, publisher) = (HSTRING::from(name), HSTRING::from(publisher));
    let id = PACKAGE_ID {
        name: PWSTR(name.as_ptr().cast_mut()),
        publisher: PWSTR(publisher.as_ptr().cast_mut()),
        ..Default::default()
    };
    let mut wide = [0u16; 128];
    let mut length = wide.len() as u32;
    // SAFETY: the names live through the call, which writes at most `length`.
    let done = unsafe { PackageFamilyNameFromId(&id, &mut length, Some(PWSTR(wide.as_mut_ptr()))) };
    (done == WIN32_ERROR(0))
        .then(|| String::from_utf16(&wide[..(length as usize).saturating_sub(1)]).ok())
        .flatten()
}

fn uri(path: &Path) -> Result<Uri> {
    Uri::CreateUri(&HSTRING::from(path))
}

pub fn register(manifest: &Path, folder: &Path) -> std::result::Result<(), String> {
    let asked = || -> Result<Option<String>> {
        let options = RegisterPackageOptions::new()?;
        options.SetDeveloperMode(true)?;
        options.SetForceUpdateFromAnyVersion(true)?;
        options.SetExternalLocationUri(&uri(folder)?)?;
        let done = PackageManager::new()?
            .RegisterPackageByUriAsync(&uri(manifest)?, &options)?
            .join()?;
        if done.IsRegistered()? {
            return Ok(None);
        }
        let (code, text) = (done.ExtendedErrorCode()?, done.ErrorText()?);
        Ok(Some(format!("{:#010x} {text}", code.0)))
    };
    match asked() {
        Ok(None) => Ok(()),
        Ok(Some(why)) => Err(why),
        Err(error) => Err(error.to_string()),
    }
}

fn of(family: &str) -> Result<Vec<HSTRING>> {
    let packages = PackageManager::new()?
        .FindPackagesByUserSecurityIdPackageFamilyName(&HSTRING::new(), &HSTRING::from(family))?;
    packages
        .into_iter()
        .map(|package| package.Id()?.FullName())
        .collect()
}

pub fn is_registered(family: &str) -> bool {
    of(family).is_ok_and(|names| !names.is_empty())
}

pub fn remove(family: &str) -> std::result::Result<(), String> {
    let removed = || -> Result<()> {
        let manager = PackageManager::new()?;
        for name in of(family)? {
            manager.RemovePackageAsync(&name)?.join()?;
        }
        Ok(())
    };
    removed().map_err(|error| error.to_string())
}

/// A null-terminated wide text, kept while Windows reads it.
pub struct Wide(Vec<u16>);

impl Wide {
    pub fn new(text: impl AsRef<std::ffi::OsStr>) -> Self {
        use std::os::windows::ffi::OsStrExt;
        Wide(text.as_ref().encode_wide().chain(Some(0)).collect())
    }

    pub fn get(&self) -> PCWSTR {
        PCWSTR(self.0.as_ptr())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_family_has_its_publishers_signs() {
        // the Xbox app's own
        let microsoft =
            "CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US";
        assert_eq!(
            family("Microsoft.GamingApp", microsoft).as_deref(),
            Some("Microsoft.GamingApp_8wekyb3d8bbwe")
        );
        let ours = family("Marelle.Home.0", crate::files::PUBLISHER).unwrap();
        assert_eq!(ours.len(), "Marelle.Home.0_".len() + 13);
        enter();
        assert!(!is_registered(&ours));
    }
}
