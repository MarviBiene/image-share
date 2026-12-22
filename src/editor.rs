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
}
type Point = (f64, f64);
struct Mark {
    tool: Tool,
    points: Vec<Point>,
    color: (f64, f64, f64),
    width: f64,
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
    drawing: bool,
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
            drawing: false,
        })
    }
    pub fn size(&self) -> Point {
        (self.original.width() as f64, self.original.height() as f64)
    }
    pub fn dirty(&self) -> bool {
        !self.marks.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) {
        self.drawing = false;
        if let Some(m) = self.marks.pop() {
            self.redo.push(m);
        }
    }
    pub fn redo(&mut self) {
        self.drawing = false;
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
        let size = self.size();
        let p = Fit::new(size, view).point(pos);
        self.drawing = p.0 >= 0. && p.1 >= 0. && p.0 < size.0 && p.1 < size.1;
        if self.drawing {
            self.redo.clear();
            self.marks.push(Mark {
                tool,
                color,
                width,
                points: vec![p],
            });
        }
    }
    pub fn update(&mut self, view: Point, pos: Point, end: bool) {
        if !self.drawing {
            return;
        }
        let size = self.size();
        let (x, y) = Fit::new(size, view).point(pos);
        if let Some(m) = self.marks.last_mut() {
            if m.tool != Tool::Pen {
                m.points.truncate(1);
            }
            m.points.push((x.clamp(0., size.0), y.clamp(0., size.1)));
        }
        self.drawing = !end;
    }
    pub fn draw(&self, c: &Context, view: Point) -> Result<(), cairo::Error> {
        let size = self.size();
        let fit = Fit::new(size, view);
        c.save()?;
        c.translate(fit.x, fit.y);
        c.scale(fit.scale, fit.scale);
        c.rectangle(0., 0., size.0, size.1);
        c.clip();
        c.set_source_surface(&self.original, 0., 0.)?;
        c.paint()?;
        c.set_line_cap(LineCap::Round);
        c.set_line_join(LineJoin::Round);
        for m in &self.marks {
            let (x, y) = m.points[0];
            if m.tool == Tool::Pen {
                let (r, g, b) = m.color;
                c.set_source_rgb(r, g, b);
                c.set_line_width(m.width);
                c.move_to(x, y);
                c.line_to(x, y);
                for &(a, b) in &m.points[1..] {
                    c.line_to(a, b);
                }
                c.stroke()?;
            } else {
                let (a, b) = *m.points.last().unwrap();
                let left = x.min(a).floor();
                let top = y.min(b).floor();
                let shade = if m.tool == Tool::White { 1. } else { 0. };
                c.set_source_rgb(shade, shade, shade);
                c.rectangle(
                    left,
                    top,
                    (x.max(a).ceil() - left).max(1.),
                    (y.max(b).ceil() - top).max(1.),
                );
                c.fill()?;
            }
        }
        c.restore()
    }
    fn render(&self) -> Result<ImageSurface, cairo::Error> {
        let out = ImageSurface::create(
            Format::ARgb32,
            self.original.width(),
            self.original.height(),
        )?;
        self.draw(&Context::new(&out)?, self.size())?;
        Ok(out)
    }
    pub fn save(&mut self) -> Result<Vec<u8>, String> {
        let out = self.render().map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        out.write_to_png(&mut bytes).map_err(|e| e.to_string())?;
        if self.dirty() {
            persist(&self.path, &bytes, true)?;
            self.original = out;
            self.marks.clear();
            self.redo.clear();
            self.drawing = false;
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
}
