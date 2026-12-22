//! El cable: enviar y recibir bytes, sin saber qué significan.

use std::io::{self, Read, Write};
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
