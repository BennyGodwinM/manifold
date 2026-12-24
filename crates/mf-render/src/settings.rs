use glam::DVec3;

/// Pulls edges toward the eye in depth so that they are not hidden by the
/// faces they bound; a property of the depth buffer, not of a model.
const EDGE_DEPTH_BIAS: f32 = 3e-4;

/// What is behind the model. Colours are sRGB.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Background {
    /// One colour.
    Solid([f32; 3]),
    /// Vertical blend.
    Gradient {
        /// Colour at the top edge.
        top: [f32; 3],
        /// Colour at the bottom edge.
        bottom: [f32; 3],
    },
}

/// A light that moves with the camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    /// Direction towards the light in view space (X right, Y up, Z to the eye).
    pub direction: DVec3,
    /// Diffuse strength.
    pub intensity: f32,
}

/// Ground grid on the plane Z = `height`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridSettings {
    /// Whether the grid is drawn.
    pub visible: bool,
    /// Distance between lines in millimetres.
    pub spacing: f64,
    /// Lines on each side of the origin.
    pub half_lines: u32,
    /// Every n-th line uses the major colour; 0 disables major lines.
    pub major_every: u32,
    /// Elevation of the plane.
    pub height: f64,
    /// Colour of ordinary lines (sRGB).
    pub color: [f32; 3],
    /// Colour of major lines.
    pub major_color: [f32; 3],
    /// Colour of the line along the X axis.
    pub x_axis_color: [f32; 3],
    /// Colour of the line along the Y axis.
    pub y_axis_color: [f32; 3],
}

impl Default for GridSettings {
    fn default() -> Self {
        Self {
            visible: false,
            spacing: 10.0,
            half_lines: 50,
            major_every: 10,
            height: 0.0,
            color: [0.12, 0.13, 0.15],
            major_color: [0.22, 0.24, 0.28],
            x_axis_color: [0.55, 0.18, 0.18],
            y_axis_color: [0.18, 0.45, 0.20],
        }
    }
}

/// All tunable values of the renderer. Colours are sRGB.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderSettings {
    /// Target size in pixels until [`crate::Renderer::resize`] is called.
    pub size: [u32; 2],
    /// Anti-aliasing samples: 1 or 4 (other values above 1 become 4).
    pub sample_count: u32,
    /// Background.
    pub background: Background,
    /// Unlit share of the face colour.
    pub ambient: f32,
    /// The two headlights.
    pub lights: [Light; 2],
    /// Whether edges are drawn.
    pub show_edges: bool,
    /// Edge colour.
    pub edge_color: [f32; 3],
    /// How far edges are pulled towards the viewer to lie on top of faces, as a
    /// fraction of the distance (perspective) or view height (parallel).
    pub edge_depth_bias: f32,
    /// Tint of selected instances and colour of their edges.
    pub selection_color: [f32; 3],
    /// Share of the selection colour in selected faces.
    pub selection_tint: f32,
    /// Tint of highlighted instances and colour of their edges.
    pub highlight_color: [f32; 3],
    /// Share of the highlight colour in highlighted faces.
    pub highlight_tint: f32,
    /// Projected sizes in pixels, descending; each one an instance falls below
    /// moves it to the next coarser level of detail.
    pub lod_pixel_thresholds: Vec<f32>,
    /// Instances projecting smaller than this are not drawn.
    pub min_pixel_size: f32,
    /// Whether the fill of a quad is blended over solids behind it. If not, it
    /// only shows against the background and solids are never tinted; the
    /// outline is depth-tested either way.
    pub quads_tint_solids: bool,
    /// Instance count from which culling runs on all cores.
    pub parallel_cull_threshold: usize,
    /// Ground grid.
    pub grid: GridSettings,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            size: [1280, 720],
            sample_count: 4,
            background: Background::Solid([0.0; 3]),
            ambient: 0.22,
            lights: [
                Light {
                    direction: DVec3::new(0.35, 0.55, 0.75),
                    intensity: 0.62,
                },
                Light {
                    direction: DVec3::new(-0.7, -0.15, 0.55),
                    intensity: 0.28,
                },
            ],
            show_edges: true,
            edge_color: [0.05, 0.06, 0.08],
            edge_depth_bias: EDGE_DEPTH_BIAS,
            selection_color: [1.0, 0.55, 0.05],
            selection_tint: 0.65,
            highlight_color: [0.25, 0.65, 1.0],
            highlight_tint: 0.45,
            lod_pixel_thresholds: vec![64.0, 24.0, 8.0],
            min_pixel_size: 0.5,
            quads_tint_solids: true,
            parallel_cull_threshold: 2000,
            grid: GridSettings::default(),
        }
    }
}
