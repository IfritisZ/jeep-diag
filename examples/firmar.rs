//! Firma lo que se publica. La llave secreta entra por la entrada estándar, nunca como argumento.
//! `… | cargo run --example firmar -- publica`          muestra la llave pública
//! `… | cargo run --example firmar -- firmar ARCHIVO`   deja ARCHIVO.firma
//! `cargo run --example firmar -- revisar ARCHIVO`      comprueba igual que la app

use ed25519_dalek::{Signer, SigningKey};
use jeep_diag::request::hex;
use jeep_diag::update;

fn secret() -> Result<SigningKey, String> {
    let mut text = String::new();
    std::io::stdin().read_line(&mut text).map_err(|e| e.to_string())?;
    let bytes = update::from_hex(text.trim()).ok_or("la llave no está en hexadecimal")?;
    Ok(SigningKey::from_bytes(&bytes.try_into().map_err(|_| "la llave no tiene 32 bytes")?))
}

fn main() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let file = |path: &str| std::fs::read(path).map_err(|e| format!("{path}: {e}"));
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["publica"] => println!("{}", hex(secret()?.verifying_key().as_bytes())),
        ["firmar", path] => {
            let signature = secret()?.sign(&file(path)?);
            std::fs::write(format!("{path}.firma"), hex(&signature.to_bytes())).map_err(|e| e.to_string())?;
        }
        ["revisar", path] => {
            let signature = String::from_utf8_lossy(&file(&format!("{path}.firma"))?).into_owned();
            let release = update::Release::open(&file(path)?, &signature, update::PUBLIC_KEY)?;
            println!("Firma correcta, versión {}", release.version);
        }
        _ => return Err("usa: publica | firmar ARCHIVO | revisar ARCHIVO".into()),
    }
    Ok(())
}
