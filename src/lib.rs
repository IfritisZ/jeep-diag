//! openOBD: diagnóstico de autos con adaptadores tipo ELM327.
//!
//! El orden de las capas, de abajo hacia arriba:
//! `link` (cable) → `elm` (adaptador) → `vehicle` / `live` (qué se pregunta)
//! → `worker` (hilo que habla con el auto) → `ui` o consola.
//! Todo lo que sale hacia el auto pasa por `request::ReadRequest`.

pub mod backup;
pub mod car;
pub mod checks;
pub mod clear;
pub mod console;
pub mod dtc;
pub mod elm;
pub mod explore;
pub mod guide;
pub mod jeep;
pub mod knowledge;
pub mod learn;
pub mod library;
pub mod link;
pub mod live;
mod mazda;
pub mod odometer;
pub mod pids;
pub mod raster;
pub mod recorder;
pub mod request;
mod sedan;
pub mod settings;
pub mod shape;
pub mod sim;
pub mod software;
mod suv;
pub mod ui;
pub mod update;
pub mod vehicle;
pub mod worker;
