//! Versiones nuevas de la app, publicadas en GitHub.
//!
//! La app mira si hay una más nueva al abrirse y avisa; nunca instala sola. Lo publicado trae
//! un listado firmado con la versión y la huella (SHA-256) de cada archivo. La firma se hace
//! con una llave que no está en GitHub: ni quien entre a la cuenta puede colar otra app.
//!
//! La versión que se reemplaza queda al lado, como "(anterior)".

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};

use crate::request::hex;

pub const PUBLIC_KEY: &str = include_str!("../recursos/clave_publica.txt");
const RELEASES: &str = "https://github.com/IfritisZ/openOBD/releases";
const MANIFEST: &str = "version.txt";
/// Ninguna versión se acerca a esto; es para no bajar cualquier cosa sin fin.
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
        Self::parse(env!("CARGO_PKG_VERSION")).expect("la versión del programa está bien escrita")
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

/// Una versión publicada, con la firma ya comprobada: solo se crea con [`Release::open`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub notes: Vec<String>,
    packages: Vec<Package>,
}

impl Release {
    pub fn open(manifest: &[u8], signature: &str, key: &str) -> Result<Self, String> {
        const BAD: &str = "La versión publicada no está firmada por nosotros. No se instala.";
        let key = from_hex(key.trim()).and_then(|k| VerifyingKey::from_bytes(&k.try_into().ok()?).ok()).ok_or(BAD)?;
        let signature = from_hex(signature.trim()).and_then(|s| Signature::from_slice(&s).ok()).ok_or(BAD)?;
        key.verify_strict(manifest, &signature).map_err(|_| BAD)?;
        std::str::from_utf8(manifest).ok().and_then(Self::parse).ok_or("No entiendo el listado de la versión nueva.".into())
    }

    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        (lines.next()? == "jeep-diag 1").then_some(())?;
        let version = Version::parse(lines.next()?.strip_prefix("version ")?)?;
        let (mut notes, mut packages) = (Vec::new(), Vec::new());
        for line in lines {
            if let Some(note) = line.strip_prefix("nota ") {
                notes.push(note.to_owned());
            } else if let Some(package) = line.strip_prefix("archivo ") {
                let [system, name, size, hash] = package.split(' ').collect::<Vec<_>>()[..] else { return None };
                let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
                let size = size.parse().ok().filter(|s| *s <= LARGEST)?;
                plain.then_some(())?;
                packages.push(Package { system: system.into(), name: name.into(), size, hash: hash.into() });
            }
        }
        Some(Self { version, notes, packages })
    }

    fn package(&self) -> Option<&Package> {
        self.packages.iter().find(|p| Some(p.system.as_str()) == system())
    }
}

/// Con qué nombre se publica para este computador. `None` si no hay versión para él.
fn system() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", _) => Some("macos"),
        ("windows", "x86_64") => Some("windows"),
        ("linux", "x86_64") => Some("linux"),
        _ => None,
    }
}

/// La versión más nueva, si la hay y sirve para este computador.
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

/// Descarga, comprueba y reemplaza. Devuelve qué hay que abrir. Si algo falla, queda la de antes.
pub fn install(release: &Release) -> Result<PathBuf, String> {
    let installed = installed()?;
    let package = release.package().ok_or("Esta versión no está para este computador.")?;
    let bytes = download(&format!("{RELEASES}/download/v{}/{}", release.version, package.name), package.size)?;
    check_package(package, &bytes)?;
    replace(&installed, &bytes, cfg!(target_os = "macos"))?;
    Ok(installed)
}

fn check_package(package: &Package, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() != package.size || !hex(&Sha256::digest(bytes)).eq_ignore_ascii_case(&package.hash) {
        return Err("La descarga llegó incompleta o cambiada. No se instaló.".into());
    }
    Ok(())
}

/// Lo que se reemplaza: la app completa en Mac, el programa en los demás.
fn installed() -> Result<PathBuf, String> {
    let program = std::env::current_exe().map_err(|e| format!("No sé dónde está instalada la app: {e}"))?;
    if !cfg!(target_os = "macos") {
        return Ok(program);
    }
    if program.components().any(|c| c.as_os_str() == "AppTranslocation") {
        return Err("Mueve la app a la carpeta Aplicaciones, ábrela desde ahí y vuelve a actualizar.".into());
    }
    let app = program.ancestors().nth(3).filter(|a| a.extension().is_some_and(|e| e == "app"));
    app.map(Path::to_owned).ok_or("Esta copia no es la app empaquetada, así que no se actualiza sola.".into())
}

/// Prepara lo nuevo al lado y recién entonces cambia los nombres.
fn replace(installed: &Path, bytes: &[u8], is_app: bool) -> Result<(), String> {
    let folder = installed.parent().ok_or("No sé en qué carpeta está la app.")?;
    let failed = |e: std::io::Error| format!("No pude actualizar en {}: {e}. Sigue la versión de antes.", folder.display());
    let work = folder.join(format!(".jeep-diag-{}", std::process::id()));
    std::fs::create_dir(&work).map_err(failed)?;
    let result = prepare(&work, bytes, is_app).and_then(|new| {
        let previous = previous(installed);
        remove(&previous).map_err(failed)?;
        std::fs::rename(installed, &previous).map_err(failed)?;
        std::fs::rename(&new, installed).map_err(|e| {
            // Vuelve a dejar la de antes en su lugar.
            let _ = std::fs::rename(&previous, installed);
            failed(e)
        })
    });
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn prepare(work: &Path, bytes: &[u8], is_app: bool) -> Result<PathBuf, String> {
    let failed = |e: std::io::Error| format!("No pude preparar la versión nueva: {e}.");
    let file = work.join("descarga");
    std::fs::write(&file, bytes).map_err(failed)?;
    if !is_app {
        #[cfg(unix)]
        std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755)).map_err(failed)?;
        return Ok(file);
    }
    let status = Command::new("/usr/bin/tar").arg("-xzf").arg(&file).arg("-C").arg(work).status().map_err(failed)?;
    let app = work.join("Jeep Diag.app");
    if !status.success() || !app.join("Contents/MacOS/jeep-diag").is_file() {
        return Err("La versión nueva no trae la app completa.".into());
    }
    Ok(app)
}

/// "Jeep Diag.app" → "Jeep Diag (anterior).app"
fn previous(installed: &Path) -> PathBuf {
    let stem = installed.file_stem().unwrap_or_default().to_string_lossy();
    let extension = installed.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    installed.with_file_name(format!("{stem} (anterior){extension}"))
}

fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Abre la app recién instalada.
pub fn launch(installed: &Path) -> std::io::Result<()> {
    if cfg!(target_os = "macos") {
        Command::new("/usr/bin/open").arg("-n").arg(installed).spawn().map(drop)
    } else {
        Command::new(installed).spawn().map(drop)
    }
}

/// Usa el `curl` del sistema: viene en Mac, en Windows 10 en adelante y en casi todo Linux.
/// Lo que baja no se cree por venir de ahí, sino por la firma.
fn download(url: &str, largest: usize) -> Result<Vec<u8>, String> {
    let mut command = Command::new(if cfg!(target_os = "macos") { "/usr/bin/curl" } else { "curl" });
    command
        .args(["--fail", "--silent", "--location", "--proto", "=https", "--connect-timeout", "10", "--max-time", "180"])
        .args(["--max-filesize", &largest.to_string(), "--url", url])
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // sin ventana negra
    let output = command.output().map_err(|e| format!("No pude usar curl para descargar: {e}."))?;
    if !output.status.success() || output.stdout.len() > largest {
        return Err("No pude descargar la versión nueva. Revisa internet e intenta otra vez.".into());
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

    const LIST: &str = "jeep-diag 1\nversion 9.0.1\nnota Algo nuevo\n\
                        archivo macos a.tar.gz 4 X\narchivo windows b.exe 4 X\narchivo linux c 4 X\n";

    fn signed(text: &str) -> (String, String) {
        let key = SigningKey::from_bytes(&[7; 32]);
        (hex(&key.sign(text.as_bytes()).to_bytes()), hex(key.verifying_key().as_bytes()))
    }

    #[test]
    fn only_our_signature_is_accepted() {
        let (signature, key) = signed(LIST);
        let release = Release::open(LIST.as_bytes(), &signature, &key).unwrap();
        assert_eq!((release.version, release.notes.len()), (Version(9, 0, 1), 1));
        // Un solo cambio en el listado, u otra llave.
        assert!(Release::open(LIST.replace("9.0.1", "9.0.2").as_bytes(), &signature, &key).is_err());
        assert!(Release::open(LIST.as_bytes(), &signature, PUBLIC_KEY).is_err());
        assert!(Release::open(LIST.as_bytes(), "", &key).is_err());
        // Un nombre que se saldría de su carpeta.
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
        let folder = std::env::temp_dir().join(format!("jeep-diag-version-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("jeep-diag.exe");
        std::fs::write(&program, "uno").unwrap();
        for (new, before) in [("dos", "uno"), ("tres", "dos")] {
            replace(&program, new.as_bytes(), false).unwrap();
            assert_eq!(std::fs::read_to_string(&program).unwrap(), new);
            assert_eq!(std::fs::read_to_string(folder.join("jeep-diag (anterior).exe")).unwrap(), before);
        }
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2, "no deja nada tirado");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_broken_app_changes_nothing() {
        let folder = std::env::temp_dir().join(format!("jeep-diag-rota-{}", std::process::id()));
        let app = folder.join("Jeep Diag.app");
        std::fs::create_dir_all(&app).unwrap();
        assert!(replace(&app, b"esto no es una app", true).is_err());
        assert!(app.is_dir());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
