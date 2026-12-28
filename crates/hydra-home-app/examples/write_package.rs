//! Writes the package's files in a folder, without telling Windows anything:
//! `makeappx pack /d <folder> /p <file>.msix` then says what it thinks of the
//! manifest.

fn main() -> std::io::Result<()> {
    use hydra_home_app::files::*;
    let mut arguments = std::env::args().skip(1);
    let (Some(folder), Some(program)) = (arguments.next(), arguments.next()) else {
        eprintln!("write_package <folder> <marelle-home.exe>");
        return Ok(());
    };
    let folder = std::path::Path::new(&folder);
    std::fs::create_dir_all(folder)?;
    let name = package_name(&folder.to_string_lossy());
    std::fs::write(folder.join(MANIFEST), manifest(&name))?;
    std::fs::write(folder.join(CAPABILITY), CAPABILITY_TEXT)?;
    std::fs::copy(program, folder.join(PROGRAM))?;
    std::fs::write(
        folder.join(LOGO),
        include_bytes!("../../hydra-gpui/resources/marelle.png"),
    )?;
    println!("{name}");
    Ok(())
}
