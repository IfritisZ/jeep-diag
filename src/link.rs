//! El cable: enviar y recibir bytes, sin saber qué significan.

use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

pub trait Link: Send {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()>;
    /// Devuelve 0 si por ahora no hay nada que leer.
    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<usize>;
}

pub struct SerialLink(Box<dyn serialport::SerialPort>);

impl SerialLink {
    pub fn open(name: &str, baud: u32) -> Result<Self, String> {
        serialport::new(name, baud)
            .timeout(Duration::from_millis(20))
            .open()
            .map(Self)
            .map_err(|e| {
                format!(
                    "No pude abrir {name}: {e}. Revisa que el adaptador esté enchufado \
                     y que ningún otro programa (AppCar, FORScan) lo esté usando."
                )
            })
    }
}

impl Link for SerialLink {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.write_all(bytes)?;
        self.0.flush()
    }

    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self.0.read(buffer) {
            Err(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => Ok(0),
            other => other,
        }
    }
}

/// Los adaptadores Wi-Fi: mandan lo mismo que el cable, por la red.
pub struct WifiLink(TcpStream);

/// La dirección con que vienen de fábrica casi todos.
pub const WIFI: &str = "192.168.0.10:35000";

impl WifiLink {
    pub fn open(address: &str) -> Result<Self, String> {
        let fail = |e: io::Error| {
            format!("No pude hablar con {address}: {e}. Conecta este computador a la red Wi-Fi del adaptador y prueba de nuevo.")
        };
        let place = address.to_socket_addrs().map_err(fail)?.next().ok_or_else(|| format!("No encuentro {address}."))?;
        let stream = TcpStream::connect_timeout(&place, Duration::from_secs(4)).map_err(fail)?;
        stream.set_read_timeout(Some(Duration::from_millis(20))).map_err(fail)?;
        stream.set_nodelay(true).map_err(fail)?;
        Ok(Self(stream))
    }
}

impl Link for WifiLink {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.write_all(bytes)
    }

    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self.0.read(buffer) {
            Ok(0) => Err(io::ErrorKind::ConnectionAborted.into()),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => Ok(0),
            other => other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortInfo {
    pub name: String,
    pub label: String,
    pub is_usb: bool,
}

/// Puertos disponibles, con los USB primero.
pub fn list_ports() -> Vec<PortInfo> {
    let mut ports: Vec<PortInfo> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        // macOS muestra cada puerto dos veces; el "tty" se queda esperando al abrir.
        .filter(|p| !p.port_name.starts_with("/dev/tty."))
        // Estos los trae macOS siempre; ninguno es un adaptador.
        .filter(|p| !p.port_name.ends_with("Bluetooth-Incoming-Port") && !p.port_name.ends_with("debug-console"))
        // En Linux, los puertos de la placa que no son de nadie.
        .filter(|p| !p.port_name.starts_with("/dev/ttyS"))
        .map(|p| {
            let short = p.port_name.trim_start_matches("/dev/").to_owned();
            match p.port_type {
                serialport::SerialPortType::UsbPort(usb) => PortInfo {
                    label: match usb.product {
                        Some(product) => format!("{product} ({short})"),
                        None => short,
                    },
                    name: p.port_name,
                    is_usb: true,
                },
                serialport::SerialPortType::BluetoothPort => {
                    PortInfo { label: format!("{short} (Bluetooth)"), name: p.port_name, is_usb: false }
                }
                _ => PortInfo {
                    is_usb: short.contains("usbserial") || short.starts_with("ttyUSB"),
                    label: short,
                    name: p.port_name,
                },
            }
        })
        .collect();
    ports.sort_by(|a, b| b.is_usb.cmp(&a.is_usb).then_with(|| a.name.cmp(&b.name)));
    ports
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wifi_adapter_talks_like_a_cable() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap().to_string();
        let adapter = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut heard = [0; 4];
            stream.read_exact(&mut heard).unwrap();
            stream.write_all(b"ELM327 v1.5\r>").unwrap();
            heard
        });
        let mut link = WifiLink::open(&address).unwrap();
        link.send(b"ATZ\r").unwrap();
        let mut told = Vec::new();
        let mut buffer = [0; 64];
        while !told.ends_with(b">") {
            let count = link.receive(&mut buffer).unwrap();
            told.extend_from_slice(&buffer[..count]);
        }
        assert_eq!((&adapter.join().unwrap(), told.as_slice()), (b"ATZ\r", &b"ELM327 v1.5\r>"[..]));
        // Al cortarse avisa, en vez de esperar para siempre.
        assert!((0..50).any(|_| link.receive(&mut buffer).is_err()));
    }
}
