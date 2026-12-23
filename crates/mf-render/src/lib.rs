//! Instanced wgpu renderer for Manifold.
//!
//! Draws a [`Scene`] of shared shapes, placed many times by instances, into an
//! offscreen texture seen through a [`Camera`]. The crate knows nothing about
//! B-rep: it consumes triangle meshes and edge line lists.
//!
//! Conventions: the world is Z-up, lengths are millimetres, instance transforms
//! are `f64` and are made camera-relative before they reach the GPU, and every
//! colour in [`RenderSettings`] and [`InstanceStyle`] is sRGB-encoded.

mod camera;
mod cull;
mod error;
mod headless;
mod mesh;
mod quads;
mod renderer;
mod scene;
mod settings;

pub use camera::{Camera, Projection, Ray, StandardView};
pub use cull::{Frustum, projected_size, select_lod, visible_lod};
pub use error::RenderError;
pub use headless::{headless_device, headless_device_with_info};
pub use mesh::{Bounds, MeshData};
pub use quads::Quad;
pub use renderer::{FrameStats, Renderer};
pub use scene::{InstanceId, InstanceStyle, Scene, ShapeId};
pub use settings::{Background, GridSettings, Light, RenderSettings};
