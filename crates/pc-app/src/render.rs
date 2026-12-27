//! Draws the solid, its edges and the ground grid with WebGL2.
#![expect(unsafe_code, reason = "every OpenGL call is marked unsafe by glow")]

use std::sync::Arc;

use egui::Color32;
use glow::HasContext as _;

use crate::display::DisplayMesh;

/// One end of a coloured line.
pub type LineEnd = ([f32; 3], Color32);

pub struct Scene {
    pub mesh: Option<Arc<DisplayMesh>>,
    /// Column-major; positions are relative to the centre of the mesh.
    pub mesh_matrix: [f32; 16],
    pub lines: Vec<LineEnd>,
    pub lines_matrix: [f32; 16],
    /// Direction from the solid to the light.
    pub light: [f32; 3],
    pub solid: Color32,
    pub edge: Color32,
    /// Draws the lines over the solid, for a sketch.
    pub lines_on_top: bool,
}

const SOLID_VERTEX: &str = "#version 300 es
layout(location = 0) in vec3 position;
layout(location = 1) in vec3 normal;
uniform mat4 matrix;
out vec3 n;
void main() {
    n = normal;
    gl_Position = matrix * vec4(position, 1.0);
}";
const SOLID_FRAGMENT: &str = "#version 300 es
precision mediump float;
uniform vec3 light;
uniform vec4 colour;
in vec3 n;
out vec4 result;
void main() {
    float l = 0.45 + 0.6 * max(dot(n, light), 0.0);
    result = vec4(min(colour.rgb * l, 1.0), 1.0);
}";
const LINE_VERTEX: &str = "#version 300 es
layout(location = 0) in vec3 position;
layout(location = 1) in vec4 colour;
uniform mat4 matrix;
out vec4 c;
void main() {
    c = colour;
    gl_Position = matrix * vec4(position, 1.0);
}";
const LINE_FRAGMENT: &str = "#version 300 es
precision mediump float;
in vec4 c;
out vec4 result;
void main() {
    result = c;
}";

/// Vertices on the graphics card, with a vec3 position first and an optional second attribute.
struct Buffer {
    vertices: glow::VertexArray,
    data: glow::Buffer,
    count: i32,
}

impl Buffer {
    unsafe fn new(gl: &glow::Context, second_size: i32) -> Result<Self, String> {
        unsafe {
            let vertices = gl.create_vertex_array()?;
            let data = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vertices));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(data));
            let stride = 4 * (3 + second_size);
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
            if second_size > 0 {
                gl.enable_vertex_attrib_array(1);
                gl.vertex_attrib_pointer_f32(1, second_size, glow::FLOAT, false, stride, 12);
            }
            Ok(Self { vertices, data, count: 0 })
        }
    }

    unsafe fn fill(&mut self, gl: &glow::Context, bytes: &[u8], count: usize) {
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.data));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
        }
        self.count = count as i32;
    }

    unsafe fn draw(&self, gl: &glow::Context, mode: u32) {
        unsafe {
            gl.bind_vertex_array(Some(self.vertices));
            gl.draw_arrays(mode, 0, self.count);
        }
    }
}

struct Resources {
    solid_program: glow::Program,
    line_program: glow::Program,
    corners: Buffer,
    edges: Buffer,
    lines: Buffer,
    /// The mesh now in `corners` and `edges`.
    loaded: Option<Arc<DisplayMesh>>,
}

/// Creates its resources at the first draw and uploads a mesh only when it changes.
#[derive(Default)]
pub struct Renderer {
    resources: Option<Resources>,
    failed: bool,
}

impl Renderer {
    pub fn draw(&mut self, gl: &glow::Context, scene: &Scene) {
        if self.failed {
            return;
        }
        if self.resources.is_none() {
            match unsafe { Resources::new(gl) } {
                Ok(r) => self.resources = Some(r),
                Err(e) => {
                    self.failed = true;
                    log::error!("The 3D view could not start: {e}");
                }
            }
        }
        if let Some(r) = &mut self.resources {
            unsafe { r.draw(gl, scene) }
        }
    }
}

unsafe fn program(gl: &glow::Context, vertex: &str, fragment: &str) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program()?;
        for (kind, source) in [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, source);
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(gl.get_shader_info_log(shader));
            }
            gl.attach_shader(program, shader);
            gl.delete_shader(shader);
        }
        gl.link_program(program);
        if gl.get_program_link_status(program) { Ok(program) } else { Err(gl.get_program_info_log(program)) }
    }
}

impl Resources {
    unsafe fn new(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            Ok(Self {
                solid_program: program(gl, SOLID_VERTEX, SOLID_FRAGMENT)?,
                line_program: program(gl, LINE_VERTEX, LINE_FRAGMENT)?,
                corners: Buffer::new(gl, 3)?,
                edges: Buffer::new(gl, 0)?,
                lines: Buffer::new(gl, 4)?,
                loaded: None,
            })
        }
    }

    unsafe fn draw(&mut self, gl: &glow::Context, scene: &Scene) {
        unsafe {
            if let Some(mesh) = &scene.mesh
                && !self.loaded.as_ref().is_some_and(|l| Arc::ptr_eq(l, mesh))
            {
                self.corners.fill(gl, bytemuck::cast_slice(&mesh.corners), mesh.corners.len());
                self.edges.fill(gl, bytemuck::cast_slice(&mesh.edges), mesh.edges.len());
                self.loaded = Some(mesh.clone());
            }
            let lines: Vec<[f32; 7]> = scene
                .lines
                .iter()
                .map(|([x, y, z], c)| {
                    let [r, g, b, a] = c.to_normalized_gamma_f32();
                    [*x, *y, *z, r, g, b, a]
                })
                .collect();
            self.lines.fill(gl, bytemuck::cast_slice(&lines), lines.len());

            // egui has already limited drawing, and so this clear, to the area of the view.
            gl.depth_mask(true);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::BLEND);

            let start = |program, matrix: &[f32; 16]| {
                gl.use_program(Some(program));
                let at = gl.get_uniform_location(program, "matrix");
                gl.uniform_matrix_4_f32_slice(at.as_ref(), false, matrix);
            };
            if scene.mesh.is_some() {
                start(self.solid_program, &scene.mesh_matrix);
                let at = |name| gl.get_uniform_location(self.solid_program, name);
                gl.uniform_3_f32_slice(at("light").as_ref(), &scene.light);
                gl.uniform_4_f32_slice(at("colour").as_ref(), &scene.solid.to_normalized_gamma_f32());
                // Push the faces back a little so that the edges on them win.
                gl.enable(glow::POLYGON_OFFSET_FILL);
                gl.polygon_offset(1.0, 1.0);
                self.corners.draw(gl, glow::TRIANGLES);
                gl.disable(glow::POLYGON_OFFSET_FILL);

                start(self.line_program, &scene.mesh_matrix);
                let [r, g, b, a] = scene.edge.to_normalized_gamma_f32();
                gl.vertex_attrib_4_f32(1, r, g, b, a);
                self.edges.draw(gl, glow::LINES);
            }
            if scene.lines_on_top {
                gl.disable(glow::DEPTH_TEST);
            }
            start(self.line_program, &scene.lines_matrix);
            self.lines.draw(gl, glow::LINES);

            // egui restores everything it uses itself, which does not include the depth test.
            gl.disable(glow::DEPTH_TEST);
            gl.bind_vertex_array(None);
        }
    }
}
