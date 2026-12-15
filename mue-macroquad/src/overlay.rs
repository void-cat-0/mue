//! Content above the page: layer hosts and teleports. Anchored popovers
//! (`anchored`) are a component in `mue-components`.

// Hidden, not private: imports through the former `overlay::layer` path still compile.
#[doc(hidden)]
pub mod layer;

pub use layer::{Layer, LayerHost, LayerHostBuilder, TeleportBuilder, layer_host, teleport};
