//! Culling, draw lists, uniforms and the grid.

use super::*;

impl Renderer {
    /// Culls, chooses levels of detail, uploads missing meshes, fills the draw
    /// list and returns the instance data grouped by (shape, level) together
    /// with the depth range of what is visible.
    pub(super) fn prepare_draws(
        &mut self,
        device: &wgpu::Device,
        scene: &Scene,
        camera: &Camera,
        aspect: f64,
    ) -> (Vec<GpuInstance>, Option<(f64, f64)>) {
        self.meshes.retain(|&id, _| scene.contains_shape(id));

        let frustum = Frustum::new(camera, aspect);
        let height = f64::from(self.targets.size[1]);
        let settings = &self.settings;
        let classify = |instance: &Instance| -> Option<usize> {
            if !instance.style.visible {
                return None;
            }
            let shape = scene.slots[instance.slot as usize].as_ref()?;
            visible_lod(
                camera,
                &frustum,
                instance.world.center() - camera.eye,
                instance.world.half_extent(),
                height,
                settings.min_pixel_size,
                &settings.lod_pixel_thresholds,
                shape.lods.len(),
            )
        };
        let levels: Vec<Option<usize>> =
            if scene.instances.len() >= settings.parallel_cull_threshold {
                scene.instances.par_iter().map(classify).collect()
            } else {
                scene.instances.iter().map(classify).collect()
            };

        // Counting sort by (shape, level).
        let mut base = Vec::with_capacity(scene.slots.len());
        let mut groups = 0;
        for slot in &scene.slots {
            base.push(groups);
            groups += slot.as_ref().map_or(0, |s| s.lods.len());
        }
        let mut counts = vec![0u32; groups];
        for (instance, level) in scene.instances.iter().zip(&levels) {
            if let Some(level) = level {
                counts[base[instance.slot as usize] + level] += 1;
            }
        }
        let mut next = Vec::with_capacity(groups);
        let mut total = 0;
        for &count in &counts {
            next.push(total);
            total += count;
        }

        self.draws.clear();
        let mut group = 0;
        for shape in scene.slots.iter().flatten() {
            for lod in 0..shape.lods.len() {
                if counts[group] > 0 {
                    let lods = self
                        .meshes
                        .entry(shape.id)
                        .or_insert_with(|| Arc::new(upload(device, &shape.lods)));
                    self.draws.push(Draw {
                        lods: Arc::clone(lods),
                        lod,
                        instances: next[group]..next[group] + counts[group],
                    });
                }
                group += 1;
            }
        }

        let forward = camera.forward();
        let mut out = vec![GpuInstance::zeroed(); total as usize];
        let mut range = None;
        for (instance, level) in scene.instances.iter().zip(&levels) {
            let Some(level) = level else { continue };
            let slot = &mut next[base[instance.slot as usize] + level];
            out[*slot as usize] = gpu_instance(instance, camera.eye);
            *slot += 1;
            if camera.projection == Projection::Parallel {
                range = merge_range(
                    range,
                    Some(depth_range(instance.world, camera.eye, forward)),
                );
            }
        }
        (out, range)
    }

    pub(super) fn uniform_data(
        &self,
        camera: &Camera,
        aspect: f64,
        depth_range: Option<(f64, f64)>,
    ) -> Uniforms {
        let s = &self.settings;
        let (near, far) = depth_range.unwrap_or((0.0, camera.distance * 2.0));
        // A little slack so biased edges and flat scenes are not clipped.
        let slack = (far - near) * 0.01 + camera.view_height() * 0.01;
        let projection = camera.projection_matrix_clipped(aspect, near - slack, far + slack);
        let view_proj = Mat4::from_cols_array_2d(
            &(projection * camera.view_rotation())
                .to_cols_array_2d()
                .map(|c| c.map(|v| v as f32)),
        );
        let [light0, light1] = s.lights.map(|l| {
            let d = (camera.orientation * l.direction).normalize_or_zero();
            [d.x as f32, d.y as f32, d.z as f32, l.intensity]
        });
        let f = camera.forward().as_vec3();
        let parallel = match camera.projection {
            Projection::Perspective => 0.0,
            Projection::Parallel => 1.0,
        };
        let (top, bottom) = match s.background {
            Background::Solid(c) => (c, c),
            Background::Gradient { top, bottom } => (top, bottom),
        };
        Uniforms {
            view_proj: view_proj.to_cols_array_2d(),
            light0,
            light1,
            forward: [f.x, f.y, f.z, parallel],
            params: [
                s.ambient,
                s.selection_tint,
                s.highlight_tint,
                s.edge_depth_bias,
            ],
            selection: linear(s.selection_color),
            highlight: linear(s.highlight_color),
            edge: linear(s.edge_color),
            background_top: linear(top),
            background_bottom: linear(bottom),
            extra: [camera.view_height() as f32, 0.0, 0.0, 0.0],
        }
    }

    pub(super) fn grid_vertices(&self, camera: &Camera) -> (Vec<Vertex>, Option<(f64, f64)>) {
        let g = &self.settings.grid;
        if !g.visible || g.half_lines == 0 {
            return (Vec::new(), None);
        }
        let half = i64::from(g.half_lines.min(10_000));
        let extent = half as f64 * g.spacing;
        let rel = |x: f64, y: f64| (DVec3::new(x, y, g.height) - camera.eye).as_vec3();
        let mut out = Vec::new();
        for i in -half..=half {
            let offset = i as f64 * g.spacing;
            let major = g.major_every != 0 && i % i64::from(g.major_every) == 0;
            let plain = if major { g.major_color } else { g.color };
            let ends = [
                // Parallel to X; the middle one is the X axis.
                (rel(-extent, offset), rel(extent, offset), g.x_axis_color),
                (rel(offset, -extent), rel(offset, extent), g.y_axis_color),
            ];
            for (a, b, axis) in ends {
                let [r, gr, bl, _] = linear(if i == 0 { axis } else { plain });
                out.extend([a, b].map(|p: Vec3| Vertex {
                    position: p.to_array(),
                    extra: [r, gr, bl],
                }));
            }
        }
        let area = Bounds::new(
            DVec3::new(-extent, -extent, g.height),
            DVec3::new(extent, extent, g.height),
        );
        (out, Some(depth_range(area, camera.eye, camera.forward())))
    }
}
