use std::sync::Arc;

use egui::epaint::PaintCallback;
use egui::mutex::Mutex;
use egui::{Align2, FontId, Key, PointerButton, Pos2, Rect, Response, Sense, Ui};
use pc_geom::Vec3;
use pc_geom::mesh::{length, sub};

use crate::camera::{Camera, StandardView};
use crate::display::DisplayMesh;
use crate::render::{LineEnd, Renderer, Scene};
use crate::theme::{Palette, palette};

const VIEW_KEYS: [Key; 7] = [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6];
const DEGREES_PER_POINT: f64 = 0.4;

#[derive(Default)]
pub struct Viewport {
    pub camera: Camera,
    pub mesh: Option<Arc<DisplayMesh>>,
    /// Fit the part as soon as there is one to fit.
    pub fit: bool,
    renderer: Arc<Mutex<Renderer>>,
}

impl Viewport {
    pub fn show(&mut self, ui: &mut Ui) -> Rect {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        if rect.width() < 1.0 || rect.height() < 1.0 {
            return rect;
        }
        let aspect = f64::from(rect.aspect_ratio());
        self.navigate(ui, &response, rect, aspect);
        if self.fit
            && let Some(mesh) = &self.mesh
        {
            self.camera.fit(&mesh.bounds, aspect);
            self.fit = false;
        }

        let colours = palette(ui.theme());
        ui.painter().rect_filled(rect, 0.0, colours.background);
        let scene = self.scene(aspect, &colours);
        let renderer = self.renderer.clone();
        ui.painter().add(PaintCallback {
            rect,
            callback: Arc::new(egui_glow::CallbackFn::new(move |_, painter| {
                renderer.lock().draw(painter.gl(), &scene);
            })),
        });
        self.triad(ui, rect, &colours);
        rect
    }

    fn navigate(&mut self, ui: &Ui, response: &Response, rect: Rect, aspect: f64) {
        let height = f64::from(rect.height());
        let pivot = self.mesh.as_ref().map_or(self.camera.target, |m| m.centre);
        let camera = &mut self.camera;
        let to_view = |p: Pos2| {
            let v = (p - rect.center()) / (rect.size() / 2.0);
            (f64::from(v.x), -f64::from(v.y))
        };

        let touch = ui.input(|i| i.multi_touch()).filter(|t| rect.contains(t.center_pos));
        if let Some(touch) = &touch {
            let (x, y) = to_view(touch.center_pos);
            camera.zoom(1.0 / f64::from(touch.zoom_delta), x, y, aspect);
            let d = touch.translation_delta;
            camera.pan(f64::from(d.x) / height, -f64::from(d.y) / height);
        } else if response.dragged() {
            let d = response.drag_delta();
            let (dx, dy) = (f64::from(d.x), f64::from(d.y));
            let modifiers = ui.input(|i| i.modifiers);
            if response.dragged_by(PointerButton::Primary) && !modifiers.shift && !modifiers.command {
                camera.orbit(-dx * DEGREES_PER_POINT, dy * DEGREES_PER_POINT, pivot);
            } else {
                camera.pan(dx / height, -dy / height);
            }
        }
        if touch.is_none()
            && response.contains_pointer()
            && let Some(pointer) = ui.input(|i| i.pointer.hover_pos())
        {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let factor = (-f64::from(scroll) / 300.0).exp() / f64::from(pinch);
            if factor != 1.0 {
                let (x, y) = to_view(pointer);
                camera.zoom(factor, x, y, aspect);
            }
        }
        self.fit |= response.double_clicked();
        if !ui.ctx().egui_wants_keyboard_input() {
            let pressed = |key| ui.input(|i| i.key_pressed(key) && i.modifiers.is_none());
            self.fit |= pressed(Key::F);
            for (key, view) in VIEW_KEYS.into_iter().zip(StandardView::ALL) {
                if pressed(key) {
                    self.camera.set_view(view);
                }
            }
        }
    }

    fn scene(&self, aspect: f64, colours: &Palette) -> Scene {
        let camera = &self.camera;
        let grid = Grid::new(camera, aspect);
        let centre = self.mesh.as_ref().map_or(camera.target, |m| m.centre);
        let size = self.mesh.as_ref().map_or(0.0, |m| m.bounds.diagonal());
        let radius = (length(sub(centre, camera.target)) + size)
            .max(length(sub(grid.origin, camera.target)) + grid.radius());
        let [right, up, back] = camera.axes();
        let light: Vec3 = std::array::from_fn(|k| 0.35 * right[k] + 0.45 * up[k] + 0.82 * back[k]);
        Scene {
            mesh: self.mesh.clone(),
            mesh_matrix: camera.matrix(centre, radius, aspect),
            lines_matrix: camera.matrix(grid.origin, radius, aspect),
            lines: grid.lines(colours),
            light: light.map(|x| x as f32),
            solid: colours.solid,
            edge: colours.edge,
        }
    }

    /// The small axis cross in the corner.
    fn triad(&self, ui: &Ui, rect: Rect, colours: &Palette) {
        let centre = rect.left_bottom() + egui::vec2(38.0, -38.0);
        let [right, up, back] = self.camera.axes();
        let mut arms = [(0, colours.axis_x, "X"), (1, colours.axis_y, "Y"), (2, colours.axis_z, "Z")];
        // Arms that point away from the viewer are drawn first.
        arms.sort_by(|a, b| back[a.0].total_cmp(&back[b.0]));
        for (k, colour, name) in arms {
            let arm = egui::vec2(right[k] as f32, -up[k] as f32) * 22.0;
            ui.painter().line_segment([centre, centre + arm], (2.0, colour));
            ui.painter().text(
                centre + arm * 1.35,
                Align2::CENTER_CENTER,
                name,
                FontId::proportional(11.0),
                colour,
            );
        }
    }
}

/// The ground grid around what is in view, with lines 1, 10, 100... mm apart.
struct Grid {
    step: f64,
    /// Number of lines on each side of the middle one.
    half: i32,
    /// On a grid crossing near the target; the lines are relative to it to stay exact in float32.
    origin: Vec3,
}

impl Grid {
    fn new(camera: &Camera, aspect: f64) -> Self {
        let span = camera.height * aspect.max(1.0);
        let step = 10_f64.powf((span / 15.0).log10().ceil());
        let near = |x: f64| (x / step).round() * step;
        let half = (span / step).ceil() as i32;
        Self { step, half, origin: [near(camera.target[0]), near(camera.target[1]), 0.0] }
    }

    fn radius(&self) -> f64 {
        1.5 * self.step * f64::from(self.half)
    }

    fn lines(&self, colours: &Palette) -> Vec<LineEnd> {
        let end = (f64::from(self.half) * self.step) as f32;
        let mut out = Vec::new();
        for i in -self.half..=self.half {
            let at = f64::from(i) * self.step;
            let on_axis = |origin: f64| (origin + at).abs() < self.step / 2.0;
            let along_y = if on_axis(self.origin[0]) { colours.axis_y } else { colours.grid };
            let along_x = if on_axis(self.origin[1]) { colours.axis_x } else { colours.grid };
            let at = at as f32;
            out.extend([([at, -end, 0.0], along_y), ([at, end, 0.0], along_y)]);
            out.extend([([-end, at, 0.0], along_x), ([end, at, 0.0], along_x)]);
        }
        out
    }
}
