//! Smart Planner core, shared by the phone app, the watch app and the watch face service.
//! All times are "local naive" seconds: the wall clock time as if it were UTC. The platform supplies the UTC offset.
pub mod absence;
#[cfg(feature = "html")]
pub mod campus;
pub mod ics;
pub mod model;
pub mod plan;
pub mod time;
pub mod update;
pub mod watchview;

pub use model::{Absence, Lesson, Snapshot};
