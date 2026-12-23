//! A profile's schedules: what nit says to its standing worker at set
//! times. The config declares some; [`Made`] are the ones made while
//! nit runs, by the standing worker itself or by its person. [`Run`]
//! says whichever are due.

mod made;
mod run;

pub use made::{Made, When};
pub use run::Run;
