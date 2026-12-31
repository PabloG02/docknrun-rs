pub mod catalog;
pub mod command;
pub mod docker;
pub mod downloads;
pub mod error;
pub mod models;
pub mod ontology;
pub mod storage;

use std::sync::OnceLock;
use tokio::runtime::{Builder, Runtime};

pub use error::{DocknrunError, Result};

/// Returns the shared multi-threaded Tokio runtime used for HTTP, Docker Engine
/// API (`bollard`), and async child-process streaming.
///
/// GPUI uses its own foreground/background executor, so running Tokio-backed
/// futures (`reqwest`, `bollard`, `tokio::process`) on this dedicated runtime
/// guarantees a reactor is always available on every OS.
pub fn runtime() -> &'static Runtime {
    static RT: OnceLock<Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        Builder::new_multi_thread()
            .worker_threads(4)
            .thread_name("docknrun-tokio")
            .enable_all()
            .build()
            .expect("failed to initialize Tokio runtime")
    })
}
