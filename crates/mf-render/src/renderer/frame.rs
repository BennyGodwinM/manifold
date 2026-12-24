//! Drawing a frame, picking and reading it back.

use super::*;

/// The unit of the frame statistics.
const MS_PER_S: f64 = 1e3;

impl Renderer {
    /// Draws a frame and returns the colour target.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        camera: &Camera,
    ) -> &wgpu::TextureView {
        let start = Instant::now();
        let [width, height] = self.targets.size;
        let aspect = f64::from(width) / f64::from(height);

        let (instances, depth_range) = self.prepare_draws(device, scene, camera, aspect);
        write_growing(
            device,
            queue,
            &mut self.instance_buffer,
            "mf-render instances",
            bytemuck::cast_slice(&instances),
        );
        let (grid, grid_depth) = self.grid_vertices(camera);
        write_growing(
            device,
            queue,
            &mut self.grid_buffer,
            "mf-render grid",
            bytemuck::cast_slice(&grid),
        );
        let mut depth_range = merge_range(depth_range, grid_depth);
        self.quads.prepare(device, &scene.quads, camera.eye);
        if camera.projection == Projection::Parallel
            && let Some(area) = Bounds::from_points(scene.quads.iter().flat_map(|q| q.corners))
        {
            depth_range = merge_range(
                depth_range,
                Some(self::depth_range(area, camera.eye, camera.forward())),
            );
        }
        queue.write_buffer(
            &self.uniforms,
            0,
            bytemuck::bytes_of(&self.uniform_data(camera, aspect, depth_range)),
        );

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("mf-render frame"),
        });
        let mut draw_calls = 0;
        let mut triangles = 0u64;
        {
            let clear = match self.settings.background {
                Background::Solid(c) | Background::Gradient { bottom: c, .. } => {
                    let [r, g, b, _] = linear(c);
                    wgpu::Color {
                        r: r.into(),
                        g: g.into(),
                        b: b.into(),
                        a: 1.0,
                    }
                }
            };
            let t = &self.targets;
            let (view, resolve_target) = match &t.msaa_view {
                Some(msaa) => (msaa, Some(&t.color_view)),
                None => (&t.color_view, None),
            };
            let mut pass = begin_pass(&mut encoder, view, resolve_target, clear, &t.depth_view);
            pass.set_bind_group(0, &self.bind_group, &[]);
            if matches!(self.settings.background, Background::Gradient { .. }) {
                pass.set_pipeline(&self.pipelines.background);
                pass.draw(0..3, 0..1);
                draw_calls += 1;
            }

            // Under the solids, which then cover the fill completely.
            if !self.settings.quads_tint_solids {
                draw_calls += self.quads.draw_fill(&mut pass);
            }

            pass.set_pipeline(&self.pipelines.face);
            let (calls, drawn) = self.draw_faces(&mut pass);
            draw_calls += calls;
            triangles += drawn;

            if self.settings.show_edges {
                pass.set_pipeline(&self.pipelines.edge);
                for draw in &self.draws {
                    let lod = &draw.lods[draw.lod];
                    let Some(edges) = &lod.edges else { continue };
                    pass.set_vertex_buffer(0, edges.slice(..));
                    pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
                    pass.draw(0..lod.edge_points, draw.instances.clone());
                    draw_calls += 1;
                }
            }

            if !grid.is_empty() {
                pass.set_pipeline(&self.pipelines.grid);
                pass.set_vertex_buffer(0, self.grid_buffer.slice(..));
                pass.draw(0..grid.len() as u32, 0..1);
                draw_calls += 1;
            }
            // Last, so that they blend over what is behind them.
            if self.settings.quads_tint_solids {
                draw_calls += self.quads.draw_fill(&mut pass);
            }
            draw_calls += self.quads.draw_outline(&mut pass);
        }
        queue.submit([encoder.finish()]);

        self.stats = FrameStats {
            instances_total: scene.instances.len(),
            instances_drawn: instances.len(),
            triangles_drawn: triangles,
            draw_calls,
            cpu_ms: start.elapsed().as_secs_f64() * MS_PER_S,
        };
        &self.targets.color_view
    }

    /// The `pick_id` under a pixel of the last rendered frame, or `None` for
    /// empty space (id 0) and positions outside the target.
    pub fn pick(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        x: u32,
        y: u32,
    ) -> Result<Option<u32>, RenderError> {
        let [width, height] = self.targets.size;
        if x >= width || y >= height {
            return Ok(None);
        }
        let t = &self.targets;
        let buffer = readback_buffer(device, u64::from(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("mf-render pick"),
        });
        {
            let mut pass = begin_pass(
                &mut encoder,
                &t.pick_view,
                None,
                wgpu::Color::TRANSPARENT,
                &t.pick_depth_view,
            );
            // Only the pixel that is read back needs to be shaded.
            pass.set_scissor_rect(x, y, 1, 1);
            pass.set_bind_group(0, &self.bind_group, &[]);
            self.quads.pick(&mut pass);
            pass.set_pipeline(&self.pipelines.pick);
            self.draw_faces(&mut pass);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &t.pick,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: None,
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        let data = read_buffer(device, &buffer)?;
        let id = data
            .first_chunk::<4>()
            .map_or(0, |b| u32::from_le_bytes(*b));
        Ok((id != 0).then_some(id))
    }

    /// Copies the colour target to memory: tightly packed RGBA rows, top first.
    pub fn read_rgba(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Vec<u8>, RenderError> {
        let [width, height] = self.targets.size;
        let row = width * 4;
        let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = readback_buffer(device, u64::from(padded) * u64::from(height));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("mf-render readback"),
        });
        encoder.copy_texture_to_buffer(
            self.targets.color.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: None,
                },
            },
            self.targets.color.size(),
        );
        queue.submit([encoder.finish()]);
        let data = read_buffer(device, &buffer)?;
        Ok(data
            .chunks_exact(padded as usize)
            .flat_map(|r| &r[..row as usize])
            .copied()
            .collect())
    }

    fn draw_faces(&self, pass: &mut wgpu::RenderPass<'_>) -> (u32, u64) {
        let (mut calls, mut triangles) = (0, 0);
        for draw in &self.draws {
            let lod = &draw.lods[draw.lod];
            let (Some(vertices), Some(indices)) = (&lod.vertices, &lod.indices) else {
                continue;
            };
            pass.set_vertex_buffer(0, vertices.slice(..));
            pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
            pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..lod.index_count, 0, draw.instances.clone());
            calls += 1;
            triangles += u64::from(lod.index_count / 3) * draw.instances.len() as u64;
        }
        (calls, triangles)
    }
}
