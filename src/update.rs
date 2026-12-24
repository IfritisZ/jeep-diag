//! New versions of the app, published on GitHub.
//!
//! The app checks for a newer one when it opens and says so; it never installs by itself. What is published
//! carries a signed list with the version and the hash (SHA-256) of each file. It is signed with a key that
//! is not on GitHub: not even someone who gets into the account can slip in another app.
//!
//! The replaced version is kept next to the new one, as "(anterior)" (previous).
//!
//! The project used to be called Jeep Diag. Installed copies up to 0.16.0 only accept a list that starts
//! with `jeep-diag 1` and a Mac package holding `Jeep Diag.app`, so releases keep that format; this version
//! accepts both names.

use crate::lang::{self, Language, Text};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};

use crate::request::hex;

pub const PUBLIC_KEY: &str = include_str!("../assets/public_key.txt");
const RELEASES: &str = "https://github.com/IfritisZ/openOBD/releases";
const MANIFEST: &str = "version.txt";
/// No version comes near this; it keeps it from downloading anything endless.
const LARGEST: usize = 100 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|p| p.parse().ok());
        let version = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }

    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).expect("the program version is well formed")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Package {
    system: String,
    name: String,
    size: usize,
    hash: String,
}

/// A published version, with its signature already verified: only created with [`Release::open`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// What changed, in each language.
    notes_es: Vec<String>,
    notes_en: Vec<String>,
    packages: Vec<Package>,
}

impl Release {
    pub fn open(manifest: &[u8], signature: &str, key: &str) -> Result<Self, String> {
        const BAD: Text = Text::new("The published version is not signed by us. It is not installed.", "La versión publicada no está firmada por nosotros. No se instala.");
        let key = from_hex(key.trim()).and_then(|k| VerifyingKey::from_bytes(&k.try_into().ok()?).ok()).ok_or(BAD.get())?;
        let signature = from_hex(signature.trim()).and_then(|s| Signature::from_slice(&s).ok()).ok_or(BAD.get())?;
        key.verify_strict(manifest, &signature).map_err(|_| BAD.get())?;
        std::str::from_utf8(manifest).ok().and_then(Self::parse).ok_or(t!("I do not understand the new version's list.", "No entiendo el listado de la versión nueva.").into())
    }

    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        ["openobd 1", "jeep-diag 1"].contains(&lines.next()?).then_some(())?;
        let version = Version::parse(lines.next()?.strip_prefix("version ")?)?;
        let (mut notes_es, mut notes_en, mut packages) = (Vec::new(), Vec::new(), Vec::new());
        for line in lines {
            if let Some(note) = line.strip_prefix("nota ") {
                notes_es.push(note.to_owned());
            } else if let Some(note) = line.strip_prefix("note ") {
                notes_en.push(note.to_owned());
            } else if let Some(package) = line.strip_prefix("archivo ") {
                let [system, name, size, hash] = package.split(' ').collect::<Vec<_>>()[..] else { return None };
                let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
                let size = size.parse().ok().filter(|s| *s <= LARGEST)?;
                plain.then_some(())?;
                packages.push(Package { system: system.into(), name: name.into(), size, hash: hash.into() });
            }
        }
        Some(Self { version, notes_es, notes_en, packages })
    }

    /// What changed, in the language in use if it was written in it.
    pub fn notes(&self) -> &[String] {
        match lang::current() {
            Language::English if !self.notes_en.is_empty() => &self.notes_en,
            _ => &self.notes_es,
        }
    }

    fn package(&self) -> Option<&Package> {
        self.packages.iter().find(|p| Some(p.system.as_str()) == system())
    }
}

/// The name it is published under for this computer. `None` if there is no version for it.
fn system() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", _) => Some("macos"),
        ("windows", "x86_64") => Some("windows"),
        ("linux", "x86_64") => Some("linux"),
        _ => None,
    }
}

/// The newest version, if there is one and it works on this computer.
pub fn check() -> Result<Option<Release>, String> {
    let latest = |name: &str| download(&format!("{RELEASES}/latest/download/{name}"), 64 * 1024);
    let manifest = latest(MANIFEST)?;
    let signature = latest(&format!("{MANIFEST}.firma"))?;
    let release = Release::open(&manifest, &String::from_utf8_lossy(&signature), PUBLIC_KEY)?;
    Ok(newer(release, Version::current()))
}

fn newer(release: Release, current: Version) -> Option<Release> {
    (release.version > current && release.package().is_some()).then_some(release)
}

/// Downloads, verifies and replaces. Returns what has to be opened. If something fails, the previous one
/// stays.
pub fn install(release: &Release) -> Result<PathBuf, String> {
    let installed = installed()?;
    let package = release.package().ok_or(t!("This version is not available for this computer.", "Esta versión no está para este computador."))?;
    let bytes = download(&format!("{RELEASES}/download/v{}/{}", release.version, package.name), package.size)?;
    check_package(package, &bytes)?;
    replace(&installed, &bytes, cfg!(target_os = "macos"))?;
    Ok(installed)
}

fn check_package(package: &Package, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() != package.size || !hex(&Sha256::digest(bytes)).eq_ignore_ascii_case(&package.hash) {
        return Err(t!("The download arrived incomplete or altered. It was not installed.", "La descarga llegó incompleta o cambiada. No se instaló.").into());
    }
    Ok(())
}

/// What gets replaced: the whole app on Mac, the program elsewhere.
fn installed() -> Result<PathBuf, String> {
    let program = std::env::current_exe().map_err(|e| tf!("I do not know where the app is installed: {e}", "No sé dónde está instalada la app: {e}"))?;
    if !cfg!(target_os = "macos") {
        return Ok(program);
    }
    if program.components().any(|c| c.as_os_str() == "AppTranslocation") {
        return Err(t!("Move the app to the Applications folder, open it from there and update again.", "Mueve la app a la carpeta Aplicaciones, ábrela desde ahí y vuelve a actualizar.").into());
    }
    let app = program.ancestors().nth(3).filter(|a| a.extension().is_some_and(|e| e == "app"));
    app.map(Path::to_owned).ok_or(t!("This copy is not the packaged app, so it does not update itself.", "Esta copia no es la app empaquetada, así que no se actualiza sola.").into())
}

/// Prepares the new one next to it and only then swaps the names.
fn replace(installed: &Path, bytes: &[u8], is_app: bool) -> Result<(), String> {
    let folder = installed.parent().ok_or(t!("I do not know which folder the app is in.", "No sé en qué carpeta está la app."))?;
    let failed = |e: std::io::Error| tf!("Could not update in {}: {e}. The previous version stays.", "No pude actualizar en {}: {e}. Sigue la versión de antes.", folder.display());
    let work = folder.join(format!(".openobd-{}", std::process::id()));
    std::fs::create_dir(&work).map_err(failed)?;
    let result = prepare(&work, bytes, is_app).and_then(|new| {
        let previous = previous(installed);
        remove(&previous).map_err(failed)?;
        std::fs::rename(installed, &previous).map_err(failed)?;
        std::fs::rename(&new, installed).map_err(|e| {
            // Puts the previous one back in its place.
            let _ = std::fs::rename(&previous, installed);
            failed(e)
        })
    });
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn prepare(work: &Path, bytes: &[u8], is_app: bool) -> Result<PathBuf, String> {
    let failed = |e: std::io::Error| tf!("Could not prepare the new version: {e}.", "No pude preparar la versión nueva: {e}.");
    let file = work.join("descarga");
    std::fs::write(&file, bytes).map_err(failed)?;
    if !is_app {
        #[cfg(unix)]
        std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755)).map_err(failed)?;
        return Ok(file);
    }
    let status = Command::new("/usr/bin/tar").arg("-xzf").arg(&file).arg("-C").arg(work).status().map_err(failed)?;
    [("openOBD.app", "openobd"), ("Jeep Diag.app", "jeep-diag")]
        .map(|(app, program)| (work.join(app), program))
        .into_iter()
        .find(|(app, program)| status.success() && app.join("Contents/MacOS").join(program).is_file())
        .map(|(app, _)| app)
        .ok_or(t!("The new version does not contain the whole app.", "La versión nueva no trae la app completa.").into())
}

/// "openOBD.app" → "openOBD (anterior).app"
fn previous(installed: &Path) -> PathBuf {
    let stem = installed.file_stem().unwrap_or_default().to_string_lossy();
    let extension = installed.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    installed.with_file_name(tf!("{stem} (previous){extension}", "{stem} (anterior){extension}"))
}

fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Opens the freshly installed app.
pub fn launch(installed: &Path) -> std::io::Result<()> {
    if cfg!(target_os = "macos") {
        Command::new("/usr/bin/open").arg("-n").arg(installed).spawn().map(drop)
    } else {
        Command::new(installed).spawn().map(drop)
    }
}

/// Uses the system's `curl`: it ships with Mac, Windows 10 onwards and almost every Linux. What it downloads
/// is trusted because of the signature, not because of where it came from.
fn download(url: &str, largest: usize) -> Result<Vec<u8>, String> {
    let mut command = Command::new(if cfg!(target_os = "macos") { "/usr/bin/curl" } else { "curl" });
    command
        .args(["--fail", "--silent", "--location", "--proto", "=https", "--connect-timeout", "10", "--max-time", "180"])
        .args(["--max-filesize", &largest.to_string(), "--url", url])
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no black window
    let output = command.output().map_err(|e| tf!("Could not use curl to download: {e}.", "No pude usar curl para descargar: {e}."))?;
    if !output.status.success() || output.stdout.len() > largest {
        return Err(t!("Could not download the new version. Check the internet connection and try again.", "No pude descargar la versión nueva. Revisa internet e intenta otra vez.").into());
    }
    Ok(output.stdout)
}

pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.is_ascii() || !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    const LIST: &str = "jeep-diag 1\nversion 9.0.1\nnota Algo nuevo\nnote Something new\n\
                        archivo macos a.tar.gz 4 X\narchivo windows b.exe 4 X\narchivo linux c 4 X\n";

    fn signed(text: &str) -> (String, String) {
        let key = SigningKey::from_bytes(&[7; 32]);
        (hex(&key.sign(text.as_bytes()).to_bytes()), hex(key.verifying_key().as_bytes()))
    }

    #[test]
    fn only_our_signature_is_accepted() {
        let (signature, key) = signed(LIST);
        let release = Release::open(LIST.as_bytes(), &signature, &key).unwrap();
        assert_eq!((release.version, release.notes()), (Version(9, 0, 1), &["Algo nuevo".to_owned()][..]));
        // A single change in the list, or another key.
        assert!(Release::open(LIST.replace("9.0.1", "9.0.2").as_bytes(), &signature, &key).is_err());
        assert!(Release::open(LIST.as_bytes(), &signature, PUBLIC_KEY).is_err());
        assert!(Release::open(LIST.as_bytes(), "", &key).is_err());
        // A name that would escape its folder.
        let sneaky = LIST.replace("a.tar.gz", "../a");
        let (signature, key) = signed(&sneaky);
        assert!(Release::open(sneaky.as_bytes(), &signature, &key).is_err());
    }

    #[test]
    fn an_older_or_equal_version_is_not_offered() {
        let release = Release::parse(LIST).unwrap();
        assert!(newer(release.clone(), Version(9, 0, 1)).is_none());
        assert!(newer(release.clone(), Version(10, 0, 0)).is_none());
        assert_eq!(newer(release, Version(0, 99, 0)).is_some(), system().is_some());
        assert!(Release::parse(&LIST.replace("jeep-diag 1", "openobd 1")).is_some());
        assert!(Release::parse(&LIST.replace("jeep-diag 1", "openobd 2")).is_none());
        assert_eq!(Version::parse("1.2"), None);
        assert_eq!(Version::parse("1.2.3.4"), None);
    }

    #[test]
    fn a_changed_download_is_rejected() {
        let hash = hex(&Sha256::digest(b"hola")).to_lowercase();
        let package = Package { system: "macos".into(), name: "a".into(), size: 4, hash };
        assert!(check_package(&package, b"hola").is_ok());
        assert!(check_package(&package, b"hol4").is_err());
        assert!(check_package(&package, b"hola ").is_err());
    }

    #[test]
    fn the_replaced_version_stays_next_to_the_new_one() {
        let folder = std::env::temp_dir().join(format!("openobd-version-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("openobd.exe");
        std::fs::write(&program, "uno").unwrap();
        for (new, before) in [("dos", "uno"), ("tres", "dos")] {
            replace(&program, new.as_bytes(), false).unwrap();
            assert_eq!(std::fs::read_to_string(&program).unwrap(), new);
            assert_eq!(std::fs::read_to_string(folder.join("openobd (anterior).exe")).unwrap(), before);
        }
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2, "leaves nothing behind");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_broken_app_changes_nothing() {
        let folder = std::env::temp_dir().join(format!("openobd-rota-{}", std::process::id()));
        let app = folder.join("openOBD.app");
        std::fs::create_dir_all(&app).unwrap();
        assert!(replace(&app, b"esto no es una app", true).is_err());
        assert!(app.is_dir());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(&folder).unwrap();
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn both_names_of_the_mac_app_can_be_installed() {
        let folder = std::env::temp_dir().join(format!("openobd-names-{}", std::process::id()));
        for (name, program) in [("openOBD.app", "openobd"), ("Jeep Diag.app", "jeep-diag")] {
            let made = folder.join("made").join(name);
            std::fs::create_dir_all(made.join("Contents/MacOS")).unwrap();
            std::fs::write(made.join("Contents/MacOS").join(program), name).unwrap();
            let mut tar = Command::new("/usr/bin/tar");
            tar.arg("-czf").arg(folder.join("a.tar.gz")).arg("-C").arg(folder.join("made")).arg(name);
            assert!(tar.status().unwrap().success());
            let installed = folder.join("Installed.app");
            std::fs::create_dir_all(&installed).unwrap();
            replace(&installed, &std::fs::read(folder.join("a.tar.gz")).unwrap(), true).unwrap();
            assert_eq!(std::fs::read_to_string(installed.join("Contents/MacOS").join(program)).unwrap(), name);
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
