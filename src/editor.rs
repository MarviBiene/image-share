//! Draw in source pixel coordinates. Always encode a fresh, flattened PNG.
use cairo::{Context, Format, ImageSurface, LineCap, LineJoin};
use gtk::glib;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

pub fn folder() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Pictures)
        .unwrap_or_else(|| glib::home_dir().join("Pictures"))
        .join("Screenshots")
}
pub fn history() -> Vec<PathBuf> {
    let mut files: Vec<_> = fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| f.file_type().is_ok_and(|t| t.is_file()))
        .map(|f| f.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|s| s.starts_with("ImageShare_") && s.ends_with(".png"))
        })
        .collect();
    files.sort_unstable_by(|a, b| b.cmp(a));
    files
}

pub(crate) fn persist(path: &Path, bytes: &[u8], replace: bool) -> Result<(), String> {
    let parent = path.parent().ok_or("Ungültiger Speicherort")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let tmp = parent.join(format!(".image-share-{}.tmp", glib::uuid_string_random()));
    let mut out = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    let result = out
        .write_all(bytes)
        .and_then(|_| out.sync_all())
        .and_then(|_| {
            if replace {
                fs::rename(&tmp, path)
            } else {
                fs::hard_link(&tmp, path)
            }
        });
    let _ = fs::remove_file(tmp);
    result.map_err(|e| format!("Speichern fehlgeschlagen. {e}"))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Pen,
    Black,
    White,
    Arrow,
    Text,
    Crop,
}
type Point = (f64, f64);
struct Mark {
    tool: Tool,
    text: String,
    points: Vec<Point>,
    color: (f64, f64, f64),
    width: f64,
}

impl Mark {
    fn rect(&self) -> (Point, Point) {
        let (x, y) = self.points[0];
        let (a, b) = *self.points.last().unwrap();
        (
            (x.min(a).floor(), y.min(b).floor()),
            (x.max(a).ceil(), y.max(b).ceil()),
        )
    }
    fn valid(&self) -> bool {
        let (x, y) = self.points[0];
        let (a, b) = *self.points.last().unwrap();
        match self.tool {
            Tool::Pen | Tool::Text => true,
            Tool::Arrow => (a - x).hypot(b - y) >= 1.,
            _ => x != a && y != b,
        }
    }
    fn paint(&self, c: &Context) -> Result<(), cairo::Error> {
        let (x, y) = self.points[0];
        let (r, g, b) = self.color;
        c.set_source_rgb(r, g, b);
        c.set_line_width(self.width);
        match self.tool {
            Tool::Pen => {
                c.move_to(x, y);
                for &(a, b) in &self.points {
                    c.line_to(a, b);
                }
                c.stroke()?;
            }
            Tool::Arrow => {
                let (a, b) = *self.points.last().unwrap();
                let len = (a - x).hypot(b - y);
                let (dx, dy) = ((a - x) / len, (b - y) / len);
                let h = (self.width * 4.).max(12.).min(len * 0.68);
                let (base_x, base_y) = (a - h * dx, b - h * dy);
                c.move_to(x, y);
                c.line_to(base_x + dx * h * 0.25, base_y + dy * h * 0.25);
                c.stroke()?;
                c.move_to(a, b);
                c.line_to(base_x - dy * h * 0.48, base_y + dx * h * 0.48);
                c.line_to(base_x + dy * h * 0.48, base_y - dx * h * 0.48);
                c.close_path();
                c.fill()?;
            }
            Tool::Text => {
                c.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
                c.set_font_size(self.width);
                c.move_to(x, y + c.font_extents()?.ascent());
                c.show_text(&self.text)?;
            }
            Tool::Crop | Tool::Black | Tool::White => {
                let ((l, t), (right, bottom)) = self.rect();
                c.rectangle(l, t, right - l, bottom - t);
                if self.tool == Tool::Crop {
                    c.set_source_rgba(0.1, 0.5, 1., 0.22);
                    c.fill_preserve()?;
                    c.set_source_rgb(0.2, 0.6, 1.);
                    c.set_line_width(2.);
                    c.stroke()?;
                } else {
                    let v = if self.tool == Tool::White { 1. } else { 0. };
                    c.set_source_rgb(v, v, v);
                    c.fill()?;
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Fit {
    scale: f64,
    x: f64,
    y: f64,
}
impl Fit {
    fn new((w, h): (f64, f64), (bw, bh): (f64, f64)) -> Self {
        let scale = (bw / w).min(bh / h).clamp(0.0001, 1.0);
        Self {
            scale,
            x: ((bw - w * scale) / 2.).floor(),
            y: ((bh - h * scale) / 2.).floor(),
        }
    }
    fn point(self, (x, y): Point) -> Point {
        ((x - self.x) / self.scale, (y - self.y) / self.scale)
    }
}

pub struct Document {
    pub path: PathBuf,
    original: ImageSurface,
    marks: Vec<Mark>,
    redo: Vec<Mark>,
    pending: Option<Mark>,
}

impl Document {
    pub fn from_capture(source: &Path) -> Result<Self, String> {
        Self::store_in(source, &folder())
    }
    pub fn store_in(source: &Path, destination: &Path) -> Result<Self, String> {
        let stamp = glib::DateTime::now_local()
            .and_then(|t| t.format("%Y-%m-%d_%H-%M-%S_%f"))
            .map_err(|e| e.to_string())?;
        let path = destination.join(format!("ImageShare_{stamp}.png"));
        let bytes = fs::read(source).map_err(|e| e.to_string())?;
        persist(&path, &bytes, false)?;
        Self::open(path)
    }
    pub fn open(path: PathBuf) -> Result<Self, String> {
        let mut file = fs::File::open(&path).map_err(|e| e.to_string())?;
        let original = ImageSurface::create_from_png(&mut file).map_err(|e| e.to_string())?;
        Ok(Self {
            path,
            original,
            marks: vec![],
            redo: vec![],
            pending: None,
        })
    }
    // Keep marks in source coordinates, even after nested crops.
    fn bounds(&self) -> (Point, Point) {
        for m in self.marks.iter().rev() {
            if m.tool == Tool::Crop {
                return m.rect();
            }
        }
        (
            (0., 0.),
            (self.original.width() as f64, self.original.height() as f64),
        )
    }
    pub fn size(&self) -> Point {
        let ((x, y), (a, b)) = self.bounds();
        (a - x, b - y)
    }
    fn source(&self, view: Point, pos: Point) -> Point {
        let (x, y) = Fit::new(self.size(), view).point(pos);
        let ((left, top), _) = self.bounds();
        (left + x, top + y)
    }
    fn clamp(&self, (x, y): Point) -> Point {
        let ((left, top), (right, bottom)) = self.bounds();
        (x.clamp(left, right), y.clamp(top, bottom))
    }
    pub fn text(&mut self, view: Point, pos: Point, text: &str, color: (f64, f64, f64), size: f64) {
        let p = self.source(view, pos);
        if p != self.clamp(p) || text.trim().is_empty() {
            return;
        }
        self.redo.clear();
        self.marks.push(Mark {
            tool: Tool::Text,
            points: vec![p],
            text: text.to_owned(),
            color,
            width: size,
        });
    }
    pub fn dirty(&self) -> bool {
        !self.marks.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) {
        self.pending = None;
        if let Some(m) = self.marks.pop() {
            self.redo.push(m);
        }
    }
    pub fn redo(&mut self) {
        self.pending = None;
        if let Some(m) = self.redo.pop() {
            self.marks.push(m);
        }
    }
    pub fn begin(
        &mut self,
        view: Point,
        pos: Point,
        tool: Tool,
        color: (f64, f64, f64),
        width: f64,
    ) {
        let p = self.source(view, pos);
        self.pending = None;
        if tool == Tool::Text || (matches!(tool, Tool::Pen | Tool::Arrow) && p != self.clamp(p)) {
            return;
        }
        self.pending = Some(Mark {
            tool,
            points: vec![self.clamp(p)],
            width,
            color,
            text: String::new(),
        });
    }
    pub fn update(&mut self, view: Point, pos: Point, end: bool) {
        let Some(mut mark) = self.pending.take() else {
            return;
        };
        if mark.tool != Tool::Pen {
            mark.points.truncate(1);
        }
        mark.points.push(self.clamp(self.source(view, pos)));
        if !end {
            self.pending = Some(mark);
            return;
        }
        if mark.valid() {
            self.redo.clear();
            self.marks.push(mark);
        }
    }
    pub fn draw(&self, c: &Context, view: Point) -> Result<(), cairo::Error> {
        self.paint(c, view, true)
    }
    fn paint(&self, c: &Context, view: Point, preview: bool) -> Result<(), cairo::Error> {
        let size = self.size();
        let fit = Fit::new(size, view);
        c.save()?;
        c.translate(fit.x, fit.y);
        c.scale(fit.scale, fit.scale);
        c.rectangle(0., 0., size.0, size.1);
        c.clip();
        let ((left, top), _) = self.bounds();
        c.translate(-left, -top);
        c.set_source_surface(&self.original, 0., 0.)?;
        c.paint()?;
        c.set_line_cap(LineCap::Round);
        c.set_line_join(LineJoin::Round);
        for m in &self.marks {
            if m.tool != Tool::Crop {
                m.paint(c)?;
            }
        }
        if preview {
            if let Some(mark) = &self.pending {
                if mark.valid() {
                    mark.paint(c)?;
                }
            }
        }
        c.restore()
    }
    fn render(&self) -> Result<ImageSurface, cairo::Error> {
        let (w, h) = self.size();
        let out = ImageSurface::create(Format::ARgb32, w as i32, h as i32)?;
        self.paint(&Context::new(&out)?, (w, h), false)?;
        Ok(out)
    }
    pub fn save(&mut self) -> Result<Vec<u8>, String> {
        if self.pending.is_some() {
            return Err("Bitte zuerst die Maustaste loslassen.".into());
        }
        let out = self.render().map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        out.write_to_png(&mut bytes).map_err(|e| e.to_string())?;
        if self.dirty() {
            persist(&self.path, &bytes, true)?;
            self.original = out;
            self.marks.clear();
            self.redo.clear();
            self.pending = None;
        }
        Ok(bytes)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    fn sample() -> Document {
        let surface = ImageSurface::create(Format::ARgb32, 16, 8).unwrap();
        let c = Context::new(&surface).unwrap();
        c.set_source_rgb(1., 0., 0.);
        c.paint().unwrap();
        let mut buf = vec![];
        surface.write_to_png(&mut buf).unwrap();
        let p = std::env::temp_dir().join(format!("{}.png", glib::uuid_string_random()));
        persist(&p, &buf, false).unwrap();
        assert!(persist(&p, b"bad", false).is_err());
        assert_eq!(
            fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o600
        );
        Document::open(p).unwrap()
    }
    fn pixel(surface: &ImageSurface, x: usize, y: usize) -> u32 {
        let offset = y * surface.stride() as usize + x * 4;
        let mut value = 0;
        surface
            .with_data(|bytes| {
                value = u32::from_ne_bytes(bytes[offset..offset + 4].try_into().unwrap())
            })
            .unwrap();
        value
    }
    #[test]
    fn black_box_is_opaque_in_export_and_local_file() {
        let mut doc = sample();
        let view = (8., 8.);
        doc.begin(view, (6.4, 5.1), Tool::Black, (1., 0., 0.), 2.);
        doc.update(view, (1.6, 2.7), true);
        doc.undo();
        assert!(!doc.dirty());
        doc.redo();
        let bytes = doc.save().unwrap();
        assert_eq!(bytes, fs::read(&doc.path).unwrap());
        let img = ImageSurface::create_from_png(&mut bytes.as_slice()).unwrap();
        for y in 0..8 {
            for x in 0..16 {
                let value = pixel(&img, x, y);
                if (3..13).contains(&x) && (1..7).contains(&y) {
                    assert_eq!(value, 0xff000000);
                } else {
                    assert_eq!(value, 0xffff0000);
                }
            }
        }
        assert!(!doc.dirty());
        fs::remove_file(doc.path).unwrap();
    }
    #[test]
    fn default_capture_is_saved_without_upload() {
        let src = sample();
        let dir = std::env::temp_dir()
            .join(glib::uuid_string_random().as_str())
            .join("Screenshots");
        let saved = Document::store_in(&src.path, &dir).unwrap();
        assert_eq!(saved.path.parent(), Some(dir.as_path()));
        assert!(saved
            .path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("ImageShare_"));
        assert_eq!(fs::read(&saved.path).unwrap(), fs::read(&src.path).unwrap());
        fs::remove_dir_all(dir.parent().unwrap()).unwrap();
        fs::remove_file(src.path).unwrap();
    }
    #[test]
    fn pen_and_white_box() {
        let mut doc = sample();
        let view = doc.size();
        doc.begin(view, (1., 4.), Tool::Pen, (0., 1., 0.), 3.);
        doc.update(view, (15., 4.), true);
        assert_eq!(pixel(&doc.render().unwrap(), 5, 4), 0xff00ff00);
        doc.begin(view, (3., 1.), Tool::White, (0., 0., 0.), 2.);
        doc.update(view, (7., 8.), true);
        assert_eq!(pixel(&doc.render().unwrap(), 5, 4), 0xffffffff);
        fs::remove_file(doc.path).unwrap();
    }

    #[test]
    fn drag_across_letterbox_clips_to_image_without_edge_artifacts() {
        let mut d = sample();
        let view = (16., 16.); // Image occupies y=4..12
        d.begin(view, (2., 0.), Tool::Black, (1., 0., 0.), 2.);
        d.update(view, (9., 3.), true);
        assert!(!d.dirty());
        d.begin(view, (9., 1.), Tool::Black, (1., 0., 0.), 2.);
        d.update(view, (2., 7.), true);
        let img = d.render().unwrap();
        for y in 0..8 {
            for x in 0..16 {
                assert_eq!(
                    pixel(&img, x, y),
                    if y < 3 && (2..9).contains(&x) {
                        0xff000000
                    } else {
                        0xffff0000
                    }
                );
            }
        }
        let wide = (24., 8.);
        d.begin(wide, (22., 9.), Tool::White, (0., 0., 0.), 1.);
        d.update(wide, (16., 5.), true);
        let png = d.save().unwrap();
        let out = ImageSurface::create_from_png(&mut png.as_slice()).unwrap();
        assert_eq!(pixel(&out, 15, 7), 0xffffffff);
        assert_eq!(pixel(&out, 11, 7), 0xffff0000);
        fs::remove_file(d.path).unwrap();
    }
    #[test]
    fn nested_crop_undo_redo_and_saved_pixels() {
        let mut d = sample();
        for (start, end) in [((14., 7.), (2., 1.)), ((1., 1.), (9., 5.))] {
            let size = d.size();
            d.begin(size, start, Tool::Crop, (0., 0., 0.), 1.);
            d.update(size, end, true);
        }
        assert_eq!(d.size(), (8., 4.));
        d.undo();
        assert_eq!(d.size(), (12., 6.));
        d.redo();
        d.begin(d.size(), (-4., -4.), Tool::Black, (1., 0., 0.), 1.);
        d.update(d.size(), (4., 4.), true);
        let bytes = d.save().unwrap();
        let out = ImageSurface::create_from_png(&mut bytes.as_slice()).unwrap();
        assert_eq!((out.width(), out.height()), (8, 4));
        for y in 0..4 {
            for x in 0..8 {
                assert_eq!(
                    pixel(&out, x, y),
                    if x < 4 { 0xff000000 } else { 0xffff0000 }
                );
            }
        }
        assert_eq!(Document::open(d.path.clone()).unwrap().size(), (8., 4.));
        assert!(!d.can_redo());
        assert!(!d.dirty());
        fs::remove_file(d.path).unwrap();
    }
    #[test]
    fn arrow_and_text_are_flattened() {
        let mut d = sample();
        d.original = ImageSurface::create(Format::ARgb32, 180, 90).unwrap();
        d.begin(d.size(), (4., 65.), Tool::Arrow, (0., 1., 0.), 5.);
        d.update(d.size(), (155., 65.), true);
        assert_eq!(pixel(&d.render().unwrap(), 60, 65), 0xff00ff00);
        d.text(d.size(), (2., 0.), "Grüße", (1., 1., 1.), 24.);
        d.undo();
        assert!(d.can_redo());
        d.redo();
        let png = d.save().unwrap();
        let img = ImageSurface::create_from_png(&mut png.as_slice()).unwrap();
        assert!((0..40).any(|y| (0..150).any(|x| pixel(&img, x, y) == 0xffffffff)));
        assert_eq!(pixel(&img, 140, 68), 0xff00ff00);
        fs::remove_file(d.path).unwrap();
    }
}
