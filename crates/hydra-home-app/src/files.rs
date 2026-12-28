//! The package's own files.

/// The program Windows opens, beside Marelle's.
pub const PROGRAM: &str = "marelle-home.exe";
pub const MANIFEST: &str = "AppxManifest.xml";
pub const CAPABILITY: &str = "CustomCapability.SCCD";
pub const LOGO: &str = "logo.png";
/// Where Marelle is.
pub const TARGET: &str = "marelle.txt";
/// The home app before Marelle, empty when Windows used its own.
pub const BEFORE: &str = "before.txt";
/// `Application Id` in the manifest.
pub const APPLICATION: &str = "App";
pub const PUBLISHER: &str = "CN=Marelle";

/// The package's name for a folder: two users of this PC each have theirs,
/// and Windows doesn't take one name in two places.
pub fn package_name(folder: &str) -> String {
    let hash = folder
        .to_lowercase()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("Marelle.Home.{hash:016x}")
}

pub fn manifest(package_name: &str) -> String {
    format!(
        r##"<?xml version="1.0" encoding="utf-8"?>
<Package
  xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:uap3="http://schemas.microsoft.com/appx/manifest/uap/windows10/3"
  xmlns:uap4="http://schemas.microsoft.com/appx/manifest/uap/windows10/4"
  xmlns:uap10="http://schemas.microsoft.com/appx/manifest/uap/windows10/10"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  xmlns:desktop6="http://schemas.microsoft.com/appx/manifest/desktop/windows10/6"
  IgnorableNamespaces="uap uap3 uap4 uap10 rescap desktop6">

  <Identity Name="{package_name}" Publisher="{PUBLISHER}" Version="1.0.0.0" ProcessorArchitecture="x64" />

  <Properties>
    <DisplayName>Marelle</DisplayName>
    <PublisherDisplayName>Marelle</PublisherDisplayName>
    <Logo>{LOGO}</Logo>
    <uap10:AllowExternalContent>true</uap10:AllowExternalContent>
    <desktop6:FileSystemWriteVirtualization>disabled</desktop6:FileSystemWriteVirtualization>
    <desktop6:RegistryWriteVirtualization>disabled</desktop6:RegistryWriteVirtualization>
  </Properties>

  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.26100.8039" MaxVersionTested="10.0.26200.7653" />
  </Dependencies>

  <Resources>
    <Resource Language="en-US" />
  </Resources>

  <Applications>
    <Application Id="{APPLICATION}" Executable="{PROGRAM}" uap10:RuntimeBehavior="win32App" uap10:TrustLevel="mediumIL">
      <uap:VisualElements
        AppListEntry="none"
        DisplayName="Marelle"
        Description="Marelle"
        BackgroundColor="#1b1120"
        Square150x150Logo="{LOGO}"
        Square44x44Logo="{LOGO}" />
      <Extensions>
        <uap3:Extension Category="windows.appExtension">
          <uap3:AppExtension Name="windows.gamingApp" Id="{APPLICATION}" DisplayName="Marelle" Description="Marelle" />
        </uap3:Extension>
      </Extensions>
    </Application>
  </Applications>

  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
    <rescap:Capability Name="unvirtualizedResources" />
    <uap4:CustomCapability Name="Microsoft.appCategory.gamingHome_8wekyb3d8bbwe" />
  </Capabilities>
</Package>
"##
    )
}

/// What lets the package ask for the home app's capability, in developer
/// mode only: the catalog that would sign it is left out (`FFFF`).
pub const CAPABILITY_TEXT: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<CustomCapabilityDescriptor xmlns="http://schemas.microsoft.com/appx/2018/sccd" xmlns:s="http://schemas.microsoft.com/appx/2018/sccd">
  <CustomCapabilities>
    <CustomCapability Name="Microsoft.appCategory.gamingHome_8wekyb3d8bbwe" />
  </CustomCapabilities>
  <AuthorizedEntities AllowAny="true"/>
  <Catalog>FFFF</Catalog>
</CustomCapabilityDescriptor>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_folder_has_its_package_and_windows_takes_its_name() {
        let mine = package_name(r"C:\Users\a\AppData\Local\Marelle Home");
        assert_eq!(mine, package_name(r"c:\users\A\appdata\local\marelle home"));
        assert_ne!(mine, package_name(r"C:\Users\b\AppData\Local\Marelle Home"));
        // 3 to 50 letters, figures, dots or dashes
        assert!((3..=50).contains(&mine.len()));
        assert!(
            mine.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        );
        let manifest = manifest(&mine);
        assert!(manifest.contains(&format!("Name=\"{mine}\"")));
        assert!(manifest.contains("Name=\"windows.gamingApp\""));
    }
}
