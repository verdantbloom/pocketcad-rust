use std::sync::Arc;

use egui::epaint::PaintCallback;
use egui::mutex::Mutex;
use egui::{Align2, FontId, Key, PointerButton, Pos2, Rect, Response, Sense, Ui};
use pc_geom::mesh::{length, sub};
use pc_geom::{Aabb, Vec2, Vec3};
use pc_sketch::Plane;

use crate::camera::{Camera, StandardView};
use crate::display::DisplayMesh;
use crate::render::{LineEnd, Renderer, Scene};
use crate::theme::{Palette, palette};

const VIEW_KEYS: [Key; 7] = [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6];
const DEGREES_PER_POINT: f64 = 0.4;

/// Looking straight at the plane of a sketch.
pub struct Flat {
    pub plane: Plane,
    pub offset: f64,
    /// What to fit; None while there is nothing to see.
    pub bounds: Option<Aabb>,
    /// The camera to go back to.
    before: Camera,
}

pub struct Viewport {
    pub camera: Camera,
    pub mesh: Option<Arc<DisplayMesh>>,
    /// Fit the part as soon as there is one to fit.
    pub fit: bool,
    pub flat: Option<Flat>,
    /// Lines in space to show with the solid.
    pub outline: Vec<[Vec3; 2]>,
    /// Where it was drawn last.
    pub rect: Rect,
    /// Frames in which a plane just turned to is still fitted, while the panels around the view find their sizes.
    settling: u8,
    renderer: Arc<Mutex<Renderer>>,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            camera: Camera::default(),
            mesh: None,
            fit: false,
            flat: None,
            outline: Vec::new(),
            rect: Rect::from_min_size(Pos2::ZERO, egui::vec2(1.0, 1.0)),
            settling: 0,
            renderer: Arc::default(),
        }
    }
}

/// The middle of an empty sketch, and how much of it is shown.
const EMPTY_HEIGHT: f64 = 100.0;

impl Viewport {
    /// Turns to the plane of a sketch, seen with sketch x to the right and y up.
    pub fn look_at(&mut self, plane: Plane, offset: f64, bounds: Option<Aabb>) {
        let before = self.flat.take().map_or_else(|| self.camera.clone(), |f| f.before);
        self.flat = Some(Flat { plane, offset, bounds, before });
        self.camera.perspective = false;
        self.camera.set_view(match plane {
            Plane::XY => StandardView::Top,
            Plane::XZ => StandardView::Front,
            Plane::YZ => StandardView::Right,
        });
        self.fit = true;
        self.settling = 3;
    }

    pub fn leave_plane(&mut self) {
        self.settling = 0;
        if let Some(flat) = self.flat.take() {
            self.camera = flat.before;
        }
    }

    /// Screen points per millimetre, when looking at a plane.
    pub fn scale(&self) -> f64 {
        f64::from(self.rect.height()) / self.camera.height
    }

    fn middle(&self) -> Vec2 {
        let plane = self.flat.as_ref().map_or(Plane::XY, |f| f.plane);
        let [x, y, _] = plane.local(self.camera.target);
        [x, y]
    }

    pub fn to_screen(&self, [x, y]: Vec2) -> Pos2 {
        let ([mx, my], scale) = (self.middle(), self.scale());
        self.rect.center() + egui::vec2(((x - mx) * scale) as f32, ((my - y) * scale) as f32)
    }

    pub fn to_sketch(&self, p: Pos2) -> Vec2 {
        let ([mx, my], scale) = (self.middle(), self.scale());
        let d = p - self.rect.center();
        [mx + f64::from(d.x) / scale, my - f64::from(d.y) / scale]
    }

    /// Where a point in space is on the screen; None when it is behind the eye.
    pub fn project(&self, p: Vec3) -> Option<Pos2> {
        let half = self.rect.height() / 2.0;
        let [x, y] = self.camera.project(p)?;
        Some(self.rect.center() + egui::vec2(x as f32 * half, -y as f32 * half))
    }

    /// Moves the picture along with the pointer.
    pub fn pan(&mut self, d: egui::Vec2) {
        let height = f64::from(self.rect.height());
        self.camera.pan(f64::from(d.x) / height, -f64::from(d.y) / height);
    }

    /// Takes the new place of the view. A sketch stays where it is on the screen when a panel or a keyboard takes
    /// room from one side, and is fitted again when the screen is turned.
    fn resize(&mut self, rect: Rect) {
        let old = std::mem::replace(&mut self.rect, rect);
        if self.flat.is_none() || old.size() == rect.size() {
            return;
        }
        if old.width() == rect.width() || old.height() == rect.height() {
            self.camera.height *= f64::from(rect.height() / old.height());
            self.pan(old.center() - rect.center());
        } else if (old.width() > old.height()) != (rect.width() > rect.height()) {
            self.fit = true;
        }
    }

    pub fn show(&mut self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        if rect.width() < 1.0 || rect.height() < 1.0 {
            return response;
        }
        self.resize(rect);
        if self.settling > 0 {
            self.settling -= 1;
            self.fit = true;
            ui.ctx().request_repaint();
        }
        let aspect = f64::from(rect.aspect_ratio());
        self.navigate(ui, &response, rect, aspect);
        if self.fit
            && let Some(flat) = &self.flat
        {
            match flat.bounds.filter(|b| b.diagonal() > 1e-3) {
                Some(bounds) => self.camera.fit(&bounds, 0.9 * aspect),
                None => {
                    self.camera.target = flat.plane.place([0.0, 0.0], flat.offset);
                    self.camera.height = EMPTY_HEIGHT / (0.9 * aspect).min(1.0);
                }
            }
            self.fit = false;
        } else if self.fit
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
        response
    }

    fn navigate(&mut self, ui: &Ui, response: &Response, rect: Rect, aspect: f64) {
        let height = f64::from(rect.height());
        let pivot = self.mesh.as_ref().map_or(self.camera.target, |m| m.centre);
        let flat = self.flat.is_some();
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
            let primary = response.dragged_by(PointerButton::Primary);
            if primary && flat {
                // The sketch decides what this does.
            } else if primary && !modifiers.shift && !modifiers.command {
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
        self.fit |= response.double_clicked() && !flat;
        if !ui.ctx().egui_wants_keyboard_input() {
            let pressed = |key| ui.input(|i| i.key_pressed(key) && i.modifiers.is_none());
            self.fit |= pressed(Key::F);
            for (key, view) in VIEW_KEYS.into_iter().zip(StandardView::ALL) {
                if pressed(key) && !flat {
                    self.camera.set_view(view);
                }
            }
        }
    }

    fn scene(&self, aspect: f64, colours: &Palette) -> Scene {
        let camera = &self.camera;
        let (plane, offset) = self.flat.as_ref().map_or((Plane::XY, 0.0), |f| (f.plane, f.offset));
        let grid = Grid::new(camera, aspect, plane, offset);
        let centre = self.mesh.as_ref().map_or(camera.target, |m| m.centre);
        let size = self.mesh.as_ref().map_or(0.0, |m| m.bounds.diagonal());
        let radius = (length(sub(centre, camera.target)) + size)
            .max(length(sub(grid.origin, camera.target)) + grid.radius());
        let [right, up, back] = camera.axes();
        let mut lines = grid.lines(colours);
        for end in self.outline.iter().flatten() {
            lines.push((sub(*end, grid.origin).map(|x| x as f32), colours.sketch.selected));
        }
        let quiet = |c: egui::Color32| {
            if self.flat.is_some() { c.lerp_to_gamma(colours.background, 0.65) } else { c }
        };
        let light: Vec3 = std::array::from_fn(|k| 0.35 * right[k] + 0.45 * up[k] + 0.82 * back[k]);
        Scene {
            mesh: self.mesh.clone(),
            mesh_matrix: camera.matrix(centre, radius, aspect),
            lines_matrix: camera.matrix(grid.origin, radius, aspect),
            lines,
            light: light.map(|x| x as f32),
            solid: quiet(colours.solid),
            edge: quiet(colours.edge),
            lines_on_top: self.flat.is_some(),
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

/// The grid on the ground or on the plane of a sketch, around what is in view, with lines 1, 10, 100... mm apart.
struct Grid {
    plane: Plane,
    step: f64,
    /// Number of lines on each side of the middle one.
    half: i32,
    /// On a grid crossing near the target; the lines are relative to it to stay exact in float32.
    origin: Vec3,
    /// The same place in the plane.
    middle: Vec2,
}

impl Grid {
    fn new(camera: &Camera, aspect: f64, plane: Plane, offset: f64) -> Self {
        let span = camera.height * aspect.max(1.0);
        let step = 10_f64.powf((span / 15.0).log10().ceil());
        let near = |x: f64| (x / step).round() * step;
        let half = (span / step).ceil() as i32;
        let [x, y, _] = plane.local(camera.target);
        let middle = [near(x), near(y)];
        Self { plane, step, half, origin: plane.place(middle, offset), middle }
    }

    fn radius(&self) -> f64 {
        1.5 * self.step * f64::from(self.half)
    }

    fn lines(&self, colours: &Palette) -> Vec<LineEnd> {
        let end = (f64::from(self.half) * self.step) as f32;
        let (first, second) = match self.plane {
            Plane::XY => (colours.axis_x, colours.axis_y),
            Plane::XZ => (colours.axis_x, colours.axis_z),
            Plane::YZ => (colours.axis_y, colours.axis_z),
        };
        // Relative to the origin of the grid, so the offset does not count.
        let place = |x: f32, y: f32| self.plane.place([x.into(), y.into()], 0.0).map(|v| v as f32);
        let mut out = Vec::new();
        for i in -self.half..=self.half {
            let at = f64::from(i) * self.step;
            let on_axis = |origin: f64| (origin + at).abs() < self.step / 2.0;
            let along_y = if on_axis(self.middle[0]) { second } else { colours.grid };
            let along_x = if on_axis(self.middle[1]) { first } else { colours.grid };
            let at = at as f32;
            out.extend([(place(at, -end), along_y), (place(at, end), along_y)]);
            out.extend([(place(-end, at), along_x), (place(end, at), along_x)]);
        }
        out
    }
}
