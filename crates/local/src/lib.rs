//! Studio Local core: process supervision, ports, catalogs and service adapters.

pub mod catalog;
pub mod databases;
pub mod install;
pub mod ports;
pub mod services;
pub mod supervisor;

pub use catalog::{AdapterDef, ServiceVersion};
pub use install::{InstalledService, download_and_install};
pub use supervisor::{LogLine, ProcessSpec, ProcessStatus, Supervisor};
