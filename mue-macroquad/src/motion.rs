//! Animation: property transitions and their curves. Enter and exit
//! animations (`presence`) and animated keyed lists (`transition_group`)
//! are components in `mue-components`.

// Hidden, not private: imports through the former `motion::transition` path still compile.
#[doc(hidden)]
pub mod transition;

pub use transition::{Driver, Interpolatable, Transition, advance, animated, register_driver};
pub(crate) use transition::{bind_projected, bind_projected_matrix, bind_property, bind_style};
