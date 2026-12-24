//! Signs what gets published. The secret key comes in through standard input, never as an argument.
//! `… | cargo run --example sign -- public`      prints the public key
//! `… | cargo run --example sign -- sign FILE`   writes FILE.firma
//! `cargo run --example sign -- check FILE`      checks it the same way the app does

use ed25519_dalek::{Signer, SigningKey};
use openobd::request::hex;
use openobd::update;

fn secret() -> Result<SigningKey, String> {
    let mut text = String::new();
    std::io::stdin().read_line(&mut text).map_err(|e| e.to_string())?;
    let bytes = update::from_hex(text.trim()).ok_or("the key is not hexadecimal")?;
    Ok(SigningKey::from_bytes(&bytes.try_into().map_err(|_| "the key is not 32 bytes long")?))
}

fn main() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let file = |path: &str| std::fs::read(path).map_err(|e| format!("{path}: {e}"));
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["public"] => println!("{}", hex(secret()?.verifying_key().as_bytes())),
        ["sign", path] => {
            let signature = secret()?.sign(&file(path)?);
            std::fs::write(format!("{path}.firma"), hex(&signature.to_bytes())).map_err(|e| e.to_string())?;
        }
        ["check", path] => {
            let signature = String::from_utf8_lossy(&file(&format!("{path}.firma"))?).into_owned();
            let release = update::Release::open(&file(path)?, &signature, update::PUBLIC_KEY)?;
            println!("Valid signature, version {}", release.version);
        }
        _ => return Err("usage: public | sign FILE | check FILE".into()),
    }
    Ok(())
}
