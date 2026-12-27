//! Direct2D/DirectWrite drawing into a premultiplied 32-bit DIB. Software rasterised:
//! the hub is small and mostly still, so this costs no GPU device, no swap chain and
//! no driver memory, and the layered window gets exact per-pixel hit testing for free.
use hub_core::theme::Color;
use std::{cell::RefCell, collections::HashMap, ffi::c_void, sync::{atomic::{AtomicU64, Ordering}, Arc, OnceLock}};
use hub_core::{arc::svg_arc, position::Dock};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dxgi::Common::*, Gdi::*},
    },
};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}

impl R {
    pub fn right(&self) -> f32 { self.x + self.w }
    pub fn bottom(&self) -> f32 { self.y + self.h }
    pub fn cx(&self) -> f32 { self.x + self.w / 2.0 }
    pub fn cy(&self) -> f32 { self.y + self.h / 2.0 }
    pub fn inset(&self, d: f32) -> R { r(self.x + d, self.y + d, (self.w - 2.0 * d).max(0.0), (self.h - 2.0 * d).max(0.0)) }
    pub fn center(&self, w: f32, h: f32) -> R { r(self.cx() - w / 2.0, self.cy() - h / 2.0, w, h) }
    pub fn has(&self, x: f32, y: f32) -> bool { x >= self.x && y >= self.y && x < self.right() && y < self.bottom() }
    pub fn clip(&self, o: &R) -> R {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        r(x, y, (self.right().min(o.right()) - x).max(0.0), (self.bottom().min(o.bottom()) - y).max(0.0))
    }
    pub fn empty(&self) -> bool { self.w <= 0.0 || self.h <= 0.0 }
    /// Cuts a strip off the left and returns it.
    pub fn take_left(&mut self, w: f32) -> R {
        let o = r(self.x, self.y, w, self.h);
        self.x += w;
        self.w -= w;
        o
    }
    pub fn take_right(&mut self, w: f32) -> R {
        self.w -= w;
        r(self.x + self.w, self.y, w, self.h)
    }
    pub fn take_top(&mut self, h: f32) -> R {
        let o = r(self.x, self.y, self.w, h);
        self.y += h;
        self.h -= h;
        o
    }
}

/// Premultiplied BGRA pixels shared between threads.
#[derive(Debug)]
pub struct Image {
    id: u64,
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
    accent: OnceLock<Option<Color>>,
    tones: OnceLock<[Color; 2]>,
}

pub type Img = Arc<Image>;

impl Image {
    pub fn new(w: u32, h: u32, px: Vec<u8>) -> Img {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        debug_assert_eq!(px.len(), (w * h * 4) as usize);
        Arc::new(Self { id: NEXT.fetch_add(1, Ordering::Relaxed), w, h, px, accent: OnceLock::new(), tones: OnceLock::new() })
    }

    /// The two leading colours, as they are; a picture of one colour gives a darker second one.
    pub fn tones(&self) -> [Color; 2] {
        *self.tones.get_or_init(|| {
            // Sorted by hue; the last slot is the plain average, for pictures without colour.
            const HUES: usize = 12;
            let mut sum = [[0f32; 4]; HUES + 1];
            for p in self.px.chunks_exact(4).step_by(7) {
                let c = [p[2] as f32 / 255.0, p[1] as f32 / 255.0, p[0] as f32 / 255.0];
                let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
                let mut add = |slot: usize, w: f32| {
                    (0..3).for_each(|k| sum[slot][k] += c[k] * w);
                    sum[slot][3] += w;
                };
                add(HUES, 1.0);
                let d = hi - lo;
                if d > 0.06 {
                    let h = if hi == c[0] { (c[1] - c[2]) / d } else if hi == c[1] { 2.0 + (c[2] - c[0]) / d } else { 4.0 + (c[0] - c[1]) / d };
                    // Coarse on purpose: a slot is thirty degrees wide.
                    add((h.rem_euclid(6.0) * 2.0) as usize % HUES, d);
                }
            }
            let color = |s: [f32; 4]| {
                let w = s[3].max(0.001);
                Color { r: s[0] / w, g: s[1] / w, b: s[2] / w, a: 1.0 }
            };
            let best = |ok: &dyn Fn(usize) -> bool| (0..HUES).filter(|i| ok(*i)).max_by(|a, b| sum[*a][3].total_cmp(&sum[*b][3]));
            let first = best(&|_| true).filter(|i| sum[*i][3] > sum[HUES][3] * 0.02);
            let a = color(sum[first.unwrap_or(HUES)]);
            let far = |i: usize, j: usize| i.abs_diff(j).min(HUES - i.abs_diff(j)) >= 2;
            let second = first.and_then(|f| best(&|i| far(i, f)).filter(|i| sum[*i][3] > sum[f][3] * 0.08));
            [a, second.map_or(a.mix(Color::hex(0), 0.45), |i| color(sum[i]))]
        })
    }

    /// A calm accent taken from the artwork, or `None` when it is colourless.
    /// Looked for once: it is asked for in every frame.
    pub fn accent(&self) -> Option<Color> {
        *self.accent.get_or_init(|| self.find_accent())
    }
    fn find_accent(&self) -> Option<Color> {
        let (mut sum, mut weight) = ([0f32; 3], 0f32);
        for p in self.px.chunks_exact(4).step_by(7) {
            let c = [p[2] as f32 / 255.0, p[1] as f32 / 255.0, p[0] as f32 / 255.0];
            let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
            let w = (hi - lo) * (hi - lo) * hi;
            weight += w;
            (0..3).for_each(|i| sum[i] += c[i] * w);
        }
        let n = self.px.len() as f32 / 28.0;
        if weight / n.max(1.0) < 0.012 {
            return None;
        }
        let c = Color { r: sum[0] / weight, g: sum[1] / weight, b: sum[2] / weight, a: 1.0 };
        // Lift dark covers to a readable lightness without changing the hue.
        let hi = c.r.max(c.g).max(c.b).max(0.01);
        let k = (0.86 / hi).max(1.0);
        Some(Color { r: c.r * k, g: c.g * k, b: c.b * k, a: 1.0 }.mix(Color::hex(0xFFFFFF), 0.22))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Font {
    Caption,
    Body,
    BodyStrong,
    Title,
    Heading,
    Display,
}

impl Font {
    fn spec(self) -> (f32, DWRITE_FONT_WEIGHT) {
        match self {
            Self::Caption => (11.5, DWRITE_FONT_WEIGHT_NORMAL),
            Self::Body => (13.0, DWRITE_FONT_WEIGHT_NORMAL),
            Self::BodyStrong => (13.0, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Self::Title => (14.5, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Self::Heading => (20.0, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Self::Display => (32.0, DWRITE_FONT_WEIGHT_MEDIUM),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Al {
    Left,
    Center,
    Right,
}

pub struct Gfx {
    d2d: ID2D1Factory,
    dw: IDWriteFactory,
    round: ID2D1StrokeStyle,
    formats: RefCell<HashMap<Font, IDWriteTextFormat>>,
    ellipsis: RefCell<HashMap<Font, IDWriteInlineObject>>,
    icons: RefCell<HashMap<&'static str, ID2D1PathGeometry>>,
    family: HSTRING,
}

static ICONS: &str = include_str!("../../../assets/icons.txt");

impl Gfx {
    pub fn new() -> Result<Self> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let round = d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                },
                None,
            )?;
            let mut fonts = None;
            dw.GetSystemFontCollection(&mut fonts, false)?;
            let has = |n: &HSTRING| {
                let (mut i, mut ok) = (0, BOOL(0));
                fonts.as_ref().is_some_and(|f| f.FindFamilyName(n, &mut i, &mut ok).is_ok() && ok.as_bool())
            };
            let family = ["Segoe UI Variable Text", "Segoe UI Variable", "Segoe UI", "Inter"]
                .map(HSTRING::from)
                .into_iter()
                .find(has)
                .unwrap_or("Segoe UI".into());
            Ok(Self { d2d, dw, round, formats: Default::default(), ellipsis: Default::default(), icons: Default::default(), family })
        }
    }

    fn format(&self, f: Font) -> Result<IDWriteTextFormat> {
        if let Some(x) = self.formats.borrow().get(&f) {
            return Ok(x.clone());
        }
        let (size, weight) = f.spec();
        let x = unsafe {
            self.dw.CreateTextFormat(&self.family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?
        };
        unsafe { self.ellipsis.borrow_mut().insert(f, self.dw.CreateEllipsisTrimmingSign(&x)?) };
        self.formats.borrow_mut().insert(f, x.clone());
        Ok(x)
    }

    fn layout(&self, s: &str, f: Font, w: f32, h: f32, wrap: bool) -> Result<IDWriteTextLayout> {
        unsafe {
            let fmt = self.format(f)?;
            let l = self.dw.CreateTextLayout(&s.encode_utf16().collect::<Vec<_>>(), &fmt, w.max(0.0), h.max(0.0))?;
            l.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
            let t = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
            l.SetTrimming(&t, self.ellipsis.borrow().get(&f))?;
            Ok(l)
        }
    }

    pub fn measure(&self, s: &str, f: Font) -> f32 {
        self.measure_wrapped(s, f, 10_000.0).0
    }

    pub fn measure_wrapped(&self, s: &str, f: Font, w: f32) -> (f32, f32) {
        let mut m = DWRITE_TEXT_METRICS::default();
        match self.layout(s, f, w, 10_000.0, w < 9_999.0) {
            Ok(l) if unsafe { l.GetMetrics(&mut m) }.is_ok() => (m.widthIncludingTrailingWhitespace, m.height),
            _ => (0.0, 0.0),
        }
    }

    fn icon(&self, name: &'static str) -> Option<ID2D1PathGeometry> {
        if let Some(g) = self.icons.borrow().get(name) {
            return Some(g.clone());
        }
        let d = ICONS.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix('|'))?;
        let g = unsafe {
            let g = self.d2d.CreatePathGeometry().ok()?;
            let s = g.Open().ok()?;
            svg_path(d, &s);
            s.Close().ok()?;
            g
        };
        self.icons.borrow_mut().insert(name, g.clone());
        Some(g)
    }
}

/// Replays SVG path data into a geometry sink. Supports everything Lucide uses.
unsafe fn svg_path(d: &str, sink: &ID2D1GeometrySink) {
    let b = d.as_bytes();
    let mut i = 0;
    let mut cmd = b' ';
    let (mut p, mut start, mut ctrl) = ((0f32, 0f32), (0f32, 0f32), (0f32, 0f32));
    let mut open = false;
    let v = |(x, y): (f32, f32)| Vector2 { X: x, Y: y };
    fn num(b: &[u8], i: &mut usize, flag: bool) -> f32 {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') {
            *i += 1;
        }
        let s = *i;
        if flag {
            *i += 1;
            return (b.get(s) == Some(&b'1')) as u8 as f32;
        }
        let mut dot = false;
        while *i < b.len() {
            match b[*i] {
                b'-' | b'+' if *i == s => {}
                b'0'..=b'9' => {}
                b'.' if !dot => dot = true,
                _ => break,
            }
            *i += 1;
        }
        std::str::from_utf8(&b[s..*i]).ok().and_then(|s| s.parse().ok()).unwrap_or(0.0)
    }
    loop {
        while i < b.len() && (b[i] == b' ' || b[i] == b',') {
            i += 1;
        }
        let Some(&c) = b.get(i) else { break };
        if c.is_ascii_alphabetic() {
            cmd = c;
            i += 1;
        } else if cmd == b'M' {
            cmd = b'L';
        } else if cmd == b'm' {
            cmd = b'l';
        }
        let o = if cmd.is_ascii_lowercase() { p } else { (0.0, 0.0) };
        let mut n = |flag| num(b, &mut i, flag);
        let up = cmd.to_ascii_uppercase();
        if up != b'M' && up != b'Z' && !open {
            sink.BeginFigure(v(p), D2D1_FIGURE_BEGIN_HOLLOW);
            start = p;
            open = true;
        }
        let mut next_ctrl = None;
        match up {
            b'M' => {
                if open {
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                p = (o.0 + n(false), o.1 + n(false));
                start = p;
                sink.BeginFigure(v(p), D2D1_FIGURE_BEGIN_HOLLOW);
                open = true;
            }
            b'L' => {
                p = (o.0 + n(false), o.1 + n(false));
                sink.AddLine(v(p));
            }
            b'H' => {
                p.0 = o.0 + n(false);
                sink.AddLine(v(p));
            }
            b'V' => {
                p.1 = o.1 + n(false);
                sink.AddLine(v(p));
            }
            b'C' | b'S' => {
                let c1 = if up == b'C' { (o.0 + n(false), o.1 + n(false)) } else { (2.0 * p.0 - ctrl.0, 2.0 * p.1 - ctrl.1) };
                let c2 = (o.0 + n(false), o.1 + n(false));
                p = (o.0 + n(false), o.1 + n(false));
                sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(c1), point2: v(c2), point3: v(p) });
                next_ctrl = Some(c2);
            }
            b'Q' => {
                let c1 = (o.0 + n(false), o.1 + n(false));
                p = (o.0 + n(false), o.1 + n(false));
                sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v(c1), point2: v(p) });
            }
            b'A' => {
                let (rx, ry, rot) = (n(false), n(false), n(false));
                let (large, sweep) = (n(true) > 0.5, n(true) > 0.5);
                let from = p;
                p = (o.0 + n(false), o.1 + n(false));
                for b in svg_arc(from, rx, ry, rot, large, sweep, p) {
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(b[0]), point2: v(b[1]), point3: v(b[2]) });
                }
            }
            b'Z' => {
                if open {
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                }
                open = false;
                p = start;
            }
            _ => break,
        }
        ctrl = next_ctrl.unwrap_or(p);
    }
    if open {
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
    }
}

/// A reusable bitmap that grows on demand and is bound to a Direct2D target.
pub struct Surface {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    pub bits: *mut u8,
    pub w: i32,
    pub h: i32,
    rt: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    images: RefCell<HashMap<u64, (ID2D1Bitmap, u32)>>,
    frame: u32,
}

impl Surface {
    pub fn new(g: &Gfx, w: i32, h: i32) -> Result<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bmp = match CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(b) => b,
                Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e);
                }
            };
            let old = SelectObject(dc, bmp.into());
            let made = (|| {
                let rt = g.d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    ..Default::default()
                })?;
                rt.BindDC(dc, &RECT { left: 0, top: 0, right: w, bottom: h })?;
                // ClearType needs an opaque background; greyscale is correct on any.
                rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                let brush = rt.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
                Ok((rt, brush))
            })();
            match made {
                Ok((rt, brush)) => {
                    Ok(Self { dc, bmp, old, bits: bits.cast(), w, h, rt, brush, images: Default::default(), frame: 0 })
                }
                Err(e) => {
                    SelectObject(dc, old);
                    let _ = DeleteObject(bmp.into());
                    let _ = DeleteDC(dc);
                    Err(e)
                }
            }
        }
    }

    /// Runs one frame. An error means the target was lost and must be recreated.
    pub fn draw<T>(&mut self, g: &Gfx, scale: f32, clear: Option<Color>, f: impl FnOnce(Painter) -> T) -> Result<T> {
        self.frame += 1;
        // Bitmaps unused for a while are released.
        let now = self.frame;
        self.images.borrow_mut().retain(|_, (_, seen)| now - *seen < 240);
        unsafe {
            self.rt.BeginDraw();
            self.rt.Clear(Some(&clear.map(col).unwrap_or_default()));
            let out = f(Painter { g, s: self, scale, dx: 0.0, dy: 0.0, alpha: 1.0 }.apply());
            self.rt.EndDraw(None, None)?;
            let _ = GdiFlush();
            Ok(out)
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

fn col(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a }
}
fn rect(q: R) -> D2D_RECT_F {
    D2D_RECT_F { left: q.x, top: q.y, right: q.right(), bottom: q.bottom() }
}

/// Drawing in logical units with a current offset and opacity.
#[derive(Clone, Copy)]
pub struct Painter<'a> {
    pub g: &'a Gfx,
    s: &'a Surface,
    pub scale: f32,
    dx: f32,
    dy: f32,
    pub alpha: f32,
}

impl Painter<'_> {
    fn apply(self) -> Self {
        let k = self.scale;
        unsafe {
            self.s.rt.SetTransform(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: self.dx * k, M32: self.dy * k });
        }
        self
    }
    pub fn set_offset(&mut self, dx: f32, dy: f32) {
        self.dx = dx;
        self.dy = dy;
        self.apply();
    }
    pub fn offset(&self) -> (f32, f32) {
        (self.dx, self.dy)
    }
    fn brush(&self, c: Color) -> &ID2D1SolidColorBrush {
        unsafe { self.s.brush.SetColor(&col(c.fade(self.alpha))) };
        &self.s.brush
    }
    pub fn fill(&self, q: R, radius: f32, c: Color) {
        if q.empty() || c.a <= 0.0 {
            return;
        }
        let rad = radius.min(q.w / 2.0).min(q.h / 2.0);
        unsafe {
            if rad <= 0.0 {
                self.s.rt.FillRectangle(&rect(q), self.brush(c));
            } else {
                self.s.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(q), radiusX: rad, radiusY: rad }, self.brush(c));
            }
        }
    }
    /// The stroke lies inside the rectangle.
    pub fn stroke(&self, q: R, radius: f32, width: f32, c: Color) {
        let q = q.inset(width / 2.0);
        let rad = (radius - width / 2.0).clamp(0.0, (q.w / 2.0).min(q.h / 2.0).max(0.0));
        unsafe {
            self.s.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(q), radiusX: rad, radiusY: rad }, self.brush(c), width, None);
        }
    }
    pub fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, c: Color) {
        unsafe {
            self.s.rt.DrawLine(Vector2 { X: x1, Y: y1 }, Vector2 { X: x2, Y: y2 }, self.brush(c), width, &self.g.round);
        }
    }
    pub fn push_clip(&self, q: R) {
        unsafe { self.s.rt.PushAxisAlignedClip(&rect(q), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    }
    /// Outline of the hub: a rounded rectangle, or attached to the edge `dock`. There the corners
    /// at the edge go from round (`ear` = -radius) over square (0) to flaring out along it.
    pub fn outline(&self, q: R, rad: f32, ear: f32, dock: Dock) -> Option<ID2D1Geometry> {
        if ear <= -rad {
            let shape = D2D1_ROUNDED_RECT { rect: rect(q), radiusX: rad, radiusY: rad };
            return unsafe { self.g.d2d.CreateRoundedRectangleGeometry(&shape) }.ok()?.cast().ok();
        }
        // Drawn along the edge (u) and away from it (v).
        let (l, d) = if dock.side() { (q.h, q.w) } else { (q.w, q.h) };
        let at = |u: f32, v: f32| match dock {
            Dock::Left => Vector2 { X: q.x + v, Y: q.y + u },
            Dock::Right => Vector2 { X: q.right() - v, Y: q.y + u },
            _ => Vector2 { X: q.x + u, Y: q.y + v },
        };
        const K: f32 = 0.5523;
        let (e, a, c) = (ear, ear.abs(), 1.0 - K);
        (|| -> Result<ID2D1Geometry> {
            unsafe {
                let g = self.g.d2d.CreatePathGeometry()?;
                let s = g.Open()?;
                let curve = |p: Vector2, q: Vector2, r: Vector2| s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: p, point2: q, point3: r });
                s.BeginFigure(at(-e, 0.0), D2D1_FIGURE_BEGIN_FILLED);
                s.AddLine(at(l + e, 0.0));
                curve(at(l + e * c, 0.0), at(l, a * c), at(l, a));
                s.AddLine(at(l, d - rad));
                curve(at(l, d - rad * c), at(l - rad * c, d), at(l - rad, d));
                s.AddLine(at(rad, d));
                curve(at(rad * c, d), at(0.0, d - rad * c), at(0.0, d - rad));
                s.AddLine(at(0.0, a));
                curve(at(0.0, a * c), at(-e * c, 0.0), at(-e, 0.0));
                s.EndFigure(D2D1_FIGURE_END_CLOSED);
                s.Close()?;
                g.cast()
            }
        })()
        .ok()
    }
    pub fn fill_shape(&self, g: &ID2D1Geometry, c: Color) {
        unsafe { self.s.rt.FillGeometry(g, self.brush(c), None) };
    }
    pub fn stroke_shape(&self, g: &ID2D1Geometry, width: f32, c: Color) {
        unsafe { self.s.rt.DrawGeometry(g, self.brush(c), width, None) };
    }
    /// Two colours running along the longer side of `q`.
    pub fn blend_shape(&self, g: &ID2D1Geometry, q: R, c: [Color; 2], alpha: f32) {
        let stops = [0, 1].map(|i| D2D1_GRADIENT_STOP { position: i as f32, color: col(c[i].alpha(alpha * self.alpha)) });
        let end = if q.w > q.h { (q.right(), q.y + q.h * 0.4) } else { (q.x + q.w * 0.4, q.bottom()) };
        let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: q.x, Y: q.y }, endPoint: Vector2 { X: end.0, Y: end.1 } };
        unsafe {
            let b = self.s.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .and_then(|s| self.s.rt.CreateLinearGradientBrush(&line, None, &s));
            if let Ok(b) = b {
                self.s.rt.FillGeometry(g, &b, None);
            }
        }
    }
    /// Clips to a shape; undone with `pop_round`.
    pub fn push_shape(&self, g: &ID2D1Geometry, bounds: R) {
        unsafe {
            let mut l = D2D1_LAYER_PARAMETERS {
                contentBounds: rect(bounds),
                geometricMask: std::mem::ManuallyDrop::new(Some(g.clone())),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: windows_numerics::Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            self.s.rt.PushLayer(&l, None);
            std::mem::ManuallyDrop::drop(&mut l.geometricMask);
        }
    }
    pub fn pop_round(&self) {
        unsafe { self.s.rt.PopLayer() };
    }
    pub fn pop_clip(&self) {
        unsafe { self.s.rt.PopAxisAlignedClip() };
    }
    /// Single line, vertically centred, trimmed with an ellipsis.
    pub fn text(&self, q: R, s: &str, f: Font, c: Color, a: Al) {
        self.text_layout(q, s, f, c, a, false);
    }
    /// Word-wrapped from the top; the last visible line is trimmed.
    pub fn para(&self, q: R, s: &str, f: Font, c: Color, a: Al) {
        self.text_layout(q, s, f, c, a, true);
    }
    fn text_layout(&self, q: R, s: &str, f: Font, c: Color, a: Al, wrap: bool) {
        if q.empty() || s.is_empty() {
            return;
        }
        let Ok(l) = self.g.layout(s, f, q.w, q.h, wrap) else { return };
        unsafe {
            let _ = l.SetTextAlignment(match a {
                Al::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Al::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Al::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            if !wrap {
                let _ = l.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            }
            self.s.rt.DrawTextLayout(Vector2 { X: q.x, Y: q.y }, &l, self.brush(c), D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }
    /// Draws a 24-unit icon scaled to `size`, centred in the rectangle.
    pub fn icon(&self, q: R, name: &'static str, size: f32, c: Color) {
        let Some(g) = self.g.icon(name) else {
            debug_assert!(false, "missing icon {name}");
            return;
        };
        let k = size / 24.0;
        let s = self.scale;
        // Snap to whole pixels so equal icons look equal.
        let snap = |v: f32| (v * s).round();
        let m = Matrix3x2 {
            M11: k * s, M12: 0.0, M21: 0.0, M22: k * s,
            M31: snap(self.dx + q.cx() - size / 2.0), M32: snap(self.dy + q.cy() - size / 2.0),
        };
        unsafe {
            self.s.rt.SetTransform(&m);
            self.s.rt.DrawGeometry(&g, self.brush(c), 1.5 / k * (size / 16.0).clamp(0.9, 1.25), &self.g.round);
        }
        self.apply();
    }
    pub fn image(&self, q: R, i: &Img, radius: f32) {
        let mut cache = self.s.images.borrow_mut();
        let e = match cache.entry(i.id) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let p = D2D1_BITMAP_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: 96.0,
                    dpiY: 96.0,
                };
                let sz = D2D_SIZE_U { width: i.w, height: i.h };
                match unsafe { self.s.rt.CreateBitmap(sz, Some(i.px.as_ptr().cast()), i.w * 4, &p) } {
                    Ok(b) => e.insert((b, 0)),
                    Err(_) => return,
                }
            }
        };
        e.1 = self.s.frame;
        // Cover the square: scale to fill, crop the longer side through the brush.
        let k = (q.w / i.w as f32).max(q.h / i.h as f32);
        let m = Matrix3x2 {
            M11: k, M12: 0.0, M21: 0.0, M22: k,
            M31: q.x + (q.w - i.w as f32 * k) / 2.0, M32: q.y + (q.h - i.h as f32 * k) / 2.0,
        };
        unsafe {
            let bp = D2D1_BRUSH_PROPERTIES { opacity: self.alpha, transform: m };
            let xp = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            };
            if let Ok(b) = self.s.rt.CreateBitmapBrush(&e.0, Some(&xp), Some(&bp)) {
                self.s.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(q), radiusX: radius, radiusY: radius }, &b);
            }
        }
    }
    /// Progress ring starting at twelve o'clock.
    pub fn ring(&self, q: R, width: f32, t: f32, track: Color, c: Color) {
        let rad = q.w.min(q.h) / 2.0 - width / 2.0;
        let (cx, cy) = (q.cx(), q.cy());
        unsafe {
            let e = D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: rad, radiusY: rad };
            self.s.rt.DrawEllipse(&e, self.brush(track), width, None);
            let t = t.clamp(0.0, 1.0);
            if t >= 0.999 {
                self.s.rt.DrawEllipse(&e, self.brush(c), width, None);
            } else if t > 0.002 {
                let a = t * std::f32::consts::TAU;
                let end = (cx + rad * a.sin(), cy - rad * a.cos());
                let _ = (|| -> Result<()> {
                    let g = self.g.d2d.CreatePathGeometry()?;
                    let s = g.Open()?;
                    s.BeginFigure(Vector2 { X: cx, Y: cy - rad }, D2D1_FIGURE_BEGIN_HOLLOW);
                    let v = |p: (f32, f32)| Vector2 { X: p.0, Y: p.1 };
                    for b in svg_arc((cx, cy - rad), rad, rad, 0.0, t > 0.5, true, end) {
                        s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(b[0]), point2: v(b[1]), point3: v(b[2]) });
                    }
                    s.EndFigure(D2D1_FIGURE_END_OPEN);
                    s.Close()?;
                    self.s.rt.DrawGeometry(&g, self.brush(c), width, &self.g.round);
                    Ok(())
                })();
            }
        }
    }
}

/// Darkness at the distance `d` from a shape: covered inside it, falling off smoothly outside.
fn dusk(d: f32, blur: f32, strength: f32) -> u32 {
    let t = (1.0 - (d + blur * 0.25) / blur).clamp(0.0, 1.0);
    (t * t * (3.0 - 2.0 * t) * t * strength * 255.0) as u32
}

/// Adds the shadow of a disc to pixels that hold other shadows already.
#[allow(clippy::too_many_arguments)]
pub fn disc_shadow(bits: *mut u8, stride: i32, w: i32, h: i32, (cx, cy): (f32, f32), rad: f32, m: i32, strength: f32) {
    let blur = m as f32 * 0.95;
    let px = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u32>(), (stride * h) as usize) };
    let reach = rad + m as f32;
    for y in ((cy - reach) as i32).max(0)..((cy + reach) as i32 + 1).min(h) {
        for x in ((cx - reach) as i32).max(0)..((cx + reach) as i32 + 1).min(w) {
            let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) - rad;
            let p = &mut px[(y * stride + x) as usize];
            *p = (*p).max(dusk(d, blur, strength) << 24);
        }
    }
}

/// Soft shadow of a rounded rectangle, written straight into premultiplied pixels.
/// `m` is the margin around the shape. Rows between the corners are copied.
#[allow(clippy::too_many_arguments)]
pub fn shadow(bits: *mut u8, stride: i32, w: i32, h: i32, m: i32, radius: f32, dy: f32, strength: f32) {
    let (fw, fh) = (w as f32, h as f32);
    let (hx, hy) = (fw / 2.0 - m as f32, fh / 2.0 - m as f32);
    let rad = radius.min(hx).min(hy);
    let blur = m as f32 * 0.95;
    let px = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u32>(), (stride * (h - 1) + w) as usize) };
    let row = |y: i32, out: &mut [u32]| {
        let qy = (y as f32 + 0.5 - fh / 2.0 - dy).abs() - hy + rad;
        for x in 0..=(w / 2) {
            let qx = (x as f32 + 0.5 - fw / 2.0).abs() - hx + rad;
            let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rad;
            let a = dusk(d, blur, strength);
            out[x as usize] = a << 24;
            out[(w - 1 - x) as usize] = a << 24;
        }
    };
    let (top, bot) = (m + rad as i32 + dy as i32 + 1, h - m - rad as i32 + dy as i32 - 1);
    let s = stride as usize;
    for y in 0..h {
        let at = y as usize * s;
        if y > top && y < bot {
            px.copy_within(top as usize * s..top as usize * s + w as usize, at);
        } else {
            row(y, &mut px[at..at + w as usize]);
        }
    }
}
