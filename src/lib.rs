//! openOBD: car diagnostics with ELM327-type adapters.
//!
//! The order of the layers, from the bottom up: `link` (cable) → `elm` (adapter) → `vehicle` / `live` (what
//! is asked) → `worker` (the thread that talks to the car) → `ui` or console. Reads go through
//! `request::ReadRequest`; the only other things that can be sent are the closed lists in `clear`, `backup`
//! and `settings`.

#[macro_use]
pub mod lang;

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
