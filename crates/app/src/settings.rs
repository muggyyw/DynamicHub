//! Settings window and first-launch introduction.
use crate::{gfx::*, model::*, quiet, sound, ui::*, win};
use hub_core::{brand, config::*, hotkey::Hotkey, position::{Align, Dock, MonitorChoice}, sound::Sound, theme::{Appearance, ACCENTS}, widgets::{Requires, WidgetId}};

const PAGES: [(&str, &str); 8] = [
    ("set.general", "settings"),
    ("set.appearance", "palette"),
    ("set.position", "monitor"),
    ("set.activities", "layout-grid"),
    ("set.interaction", "mouse-pointer-click"),
    ("set.privacy", "shield"),
    ("set.advanced", "wrench"),
    ("set.about", "info"),
];

pub const SIZE: (f32, f32) = (860.0, 620.0);
pub const MIN: (f32, f32) = (720.0, 460.0);

#[derive(Default)]
pub struct State {
    pub page: usize,
    /// Introduction step, while it is being shown.
    pub intro: Option<usize>,
}

/// Lays out labelled rows from top to bottom.
struct Rows<'u, 'a> {
    ui: &'u mut Ui<'a>,
    x: f32,
    y: f32,
    w: f32,
    dirty: bool,
    n: usize,
}

impl Rows<'_, '_> {
    fn section(&mut self, k: &str) {
        self.y += 14.0;
        let t = self.ui.t(k);
        self.ui.text(r(self.x, self.y, self.w, 22.0), t, Font::BodyStrong, self.ui.th.text2, Al::Left);
        self.y += 28.0;
    }
    /// Draws the texts and returns the area for the control.
    fn row(&mut self, k: &str, ctl: f32) -> R {
        let label = self.ui.t(k).to_owned();
        let desc = self.ui.t(&format!("{k}.d")).to_owned();
        self.row_text(&label, &desc, ctl)
    }
    fn row_text(&mut self, label: &str, desc: &str, ctl: f32) -> R {
        self.n += 1;
        let tw = self.w - ctl - 48.0;
        let dh = if desc.is_empty() { 0.0 } else { self.ui.p.g.measure_wrapped(desc, Font::Caption, tw).1 };
        let h = (dh + if desc.is_empty() { 44.0 } else { 38.0 }).max(44.0);
        let q = r(self.x, self.y, self.w, h);
        self.ui.p.fill(q, 10.0, self.ui.th.surface);
        self.ui.p.stroke(q, 10.0, 1.0, self.ui.th.border);
        if desc.is_empty() {
            self.ui.label(r(q.x + 16.0, q.y, tw, h), label);
        } else {
            self.ui.label(r(q.x + 16.0, q.y + 8.0, tw, 20.0), label);
            self.ui.para(r(q.x + 16.0, q.y + 28.0, tw, dh + 2.0), desc, Font::Caption, self.ui.th.text2);
        }
        self.y += h + 6.0;
        r(q.right() - ctl - 14.0, q.y + (h - 32.0) / 2.0, ctl, 32.0)
    }
    fn toggle(&mut self, k: &str, v: &mut bool) -> bool {
        let q = self.row(k, 44.0);
        let n = self.ui.t(k);
        let hit = self.ui.toggle(id(k, 0), q, n, v);
        self.dirty |= hit;
        hit
    }
    #[allow(clippy::too_many_arguments)]
    fn slider(&mut self, k: &str, v: &mut f32, lo: f32, hi: f32, step: f32, show: impl Fn(f32) -> String) {
        let mut q = self.row(k, 260.0);
        let t = show(*v);
        self.ui.text(q.take_right(58.0), &t, Font::Caption, self.ui.th.text2, Al::Right);
        let (n, c) = (self.ui.t(k), self.ui.th.accent);
        if let Some(x) = self.ui.slider(id(k, 0), q, *v, lo, hi, n, &t, c) {
            let x = (x / step).round() * step;
            self.dirty |= x != *v;
            *v = x.clamp(lo, hi);
        }
    }
    fn slider_u(&mut self, k: &str, v: &mut u32, lo: u32, hi: u32, step: u32, show: impl Fn(f32) -> String) {
        let mut f = *v as f32;
        self.slider(k, &mut f, lo as f32, hi as f32, step as f32, show);
        *v = f as u32;
    }
    fn choice<T: PartialEq + Clone>(&mut self, k: &str, v: &mut T, items: &[(T, &str)]) {
        let names: Vec<&str> = items.iter().map(|i| self.ui.t(i.1)).collect();
        let w = names.iter().map(|n| self.ui.p.g.measure(n, Font::Body) + 26.0).fold(64.0, f32::max) * items.len() as f32;
        let q = self.row(k, w.min(400.0));
        let cur = items.iter().position(|i| i.0 == *v).unwrap_or(0);
        if let Some(i) = self.ui.segmented(id(k, 0), q, &names, cur) {
            *v = items[i].0.clone();
            self.dirty = true;
        }
    }
    fn buttons(&mut self, k: &str, items: &[&str]) -> Option<usize> {
        let w: Vec<f32> = items.iter().map(|b| self.ui.button_width(self.ui.t(b), false)).collect();
        let mut q = self.row(k, w.iter().sum::<f32>() + 8.0 * (w.len() - 1) as f32);
        let mut out = None;
        for (i, b) in items.iter().enumerate() {
            let t = self.ui.t(b);
            if self.ui.button(id(k, i + 1), q.take_left(w[i]), t, false) {
                out = Some(i);
            }
            q.take_left(8.0);
        }
        out
    }
    /// Editable list of names, such as excluded applications.
    fn list(&mut self, k: &str, v: &mut Vec<String>, input: Option<&mut String>) {
        if let Some(s) = input {
            let q = self.row(k, 240.0);
            let mut e = q;
            let add = e.take_right(32.0);
            e.w -= 6.0;
            let hint = self.ui.t("list.hint");
            let enter = self.ui.edit(id(k, 0), e, s, hint, 80);
            let ok = !s.trim().is_empty() && v.len() < 100;
            let n = self.ui.t("add");
            let c = self.ui.th.accent;
            if (self.ui.icon_button_with(id(k, 1), add, "plus", n, 15.0, c, ok) || enter) && ok {
                let t = std::mem::take(s).trim().to_owned();
                if !v.contains(&t) {
                    v.push(t);
                }
                self.dirty = true;
            }
        } else if !v.is_empty() {
            self.row(k, 0.0);
        }
        let mut gone = None;
        for (i, name) in v.iter().enumerate() {
            let q = r(self.x + 16.0, self.y - 2.0, self.w - 30.0, 28.0);
            self.ui.caption(q, name);
            let n = format!("{} {name}", self.ui.t("delete"));
            let c = self.ui.th.muted;
            if self.ui.icon_button_with(id(k, 10 + i), r(q.right() - 28.0, q.y, 28.0, 28.0), "x", &n, 13.0, c, true) {
                gone = Some(i);
            }
            self.y += 28.0;
        }
        if let Some(i) = gone {
            v.remove(i);
            self.dirty = true;
        }
    }
}

pub fn draw(ui: &mut Ui, m: &mut Model, st: &mut State, q: R) {
    if st.intro.is_some() {
        return intro(ui, m, st, q);
    }
    let mut b = q;
    let side = b.take_left(208.0);
    ui.p.fill(side, 0.0, ui.th.surface);
    ui.p.fill(r(side.right() - 1.0, side.y, 1.0, side.h), 0.0, ui.th.border);
    for (i, (k, icon)) in PAGES.iter().enumerate() {
        let c = r(side.x + 10.0, side.y + 14.0 + i as f32 * 38.0, side.w - 20.0, 34.0);
        let on = st.page == i;
        let n = ui.t(k);
        let a = ui.anim(id("page", i), 2, on as u8 as f32, ui.motion.content());
        ui.p.fill(c, 8.0, if ui.th.high_contrast { ui.th.accent.fade(a) } else { ui.th.elevated.fade(a) });
        if ui.hit_role(id("page", i), c, n, 8.0, Role::Tab, on) && !on {
            st.page = i;
            m.forms.capture = None;
            m.forms.confirm = None;
        }
        let col = if on && ui.th.high_contrast { ui.th.on_accent } else if on { ui.th.text } else { ui.th.text2 };
        let mut t = c;
        ui.p.icon(t.take_left(38.0), icon, 15.5, col);
        ui.p.text(t, n, if on { Font::BodyStrong } else { Font::Body }, col, Al::Left);
    }
    let body = r(b.x, b.y, b.w - 4.0, b.h);
    let page = st.page;
    ui.scroll(id("body", page), body, |ui, o| {
        let w = (o.w - 56.0).min(760.0);
        ui.text(r(o.x + 28.0, o.y + 18.0, w, 32.0), ui.t(PAGES[page].0), Font::Heading, ui.th.text, Al::Left);
        let mut rows = Rows { ui, x: o.x + 28.0, y: o.y + 62.0, w, dirty: false, n: 0 };
        match page {
            0 => general(&mut rows, m),
            1 => appearance(&mut rows, m),
            2 => position(&mut rows, m),
            3 => activities(&mut rows, m),
            4 => interaction(&mut rows, m),
            5 => privacy(&mut rows, m),
            6 => advanced(&mut rows, m),
            _ => about(&mut rows, m),
        }
        if rows.dirty {
            m.go(Cmd::Apply);
        }
        rows.y - o.y + 28.0
    });
}

fn language(g: &mut Rows, m: &mut Model) {
    g.choice("set.lang", &mut m.s.language, &[(Language::System, "system"), (Language::En, "lang.en"), (Language::Tr, "lang.tr")]);
}

fn autostart(g: &mut Rows, m: &mut Model) {
    let mut v = m.autostart;
    let q = g.row("set.startup", 44.0);
    let n = g.ui.t("set.startup");
    if g.ui.toggle(id("set.startup", 0), q, n, &mut v) {
        m.go(Cmd::Autostart(v));
    }
}

fn general(g: &mut Rows, m: &mut Model) {
    g.toggle("set.enable", &mut m.s.enabled);
    autostart(g, m);
    g.toggle("set.start_hidden", &mut m.s.start_hidden);
    g.toggle("set.tray", &mut m.s.tray_icon);
    language(g, m);
    g.choice("set.time", &mut m.s.time_format, &[(TimeFormat::System, "system"), (TimeFormat::H24, "time.24"), (TimeFormat::H12, "time.12")]);
    g.section("set.shortcuts");
    let mut gone = None;
    let n = m.s.shortcuts.len();
    for i in 0..n {
        let s = m.s.shortcuts[i].clone();
        let mut q = g.row_text(&s.name, &s.target, 230.0);
        if g.ui.icon_button(id("lnkdel", i), q.take_right(32.0), "x", &format!("{} {}", g.ui.t("delete"), s.name)) {
            gone = Some(i);
        }
        let up = g.ui.th.text;
        if g.ui.icon_button_with(id("lnkup", i), q.take_right(32.0), "chevron-up", g.ui.t("move_up"), 15.0, up, i > 0) {
            m.s.shortcuts.swap(i, i - 1);
            g.dirty = true;
        }
        q.w -= 6.0;
        let t = q.take_right(44.0);
        let mut v = s.track;
        g.ui.caption(q, g.ui.t("set.track"));
        if g.ui.toggle(id("lnktrack", i), t, g.ui.t("set.track"), &mut v) {
            m.s.shortcuts[i].track = v;
            g.dirty = true;
        }
    }
    if let Some(i) = gone {
        m.s.shortcuts.remove(i);
        g.dirty = true;
    }
    match g.buttons("set.addlink", &["set.pick_app", "set.pick_folder"]) {
        Some(0) => m.go(Cmd::PickShortcut(false)),
        Some(_) => m.go(Cmd::PickShortcut(true)),
        None => {}
    }
    let mut q = g.row("set.addurl", 330.0);
    let add = q.take_right(32.0);
    q.w -= 6.0;
    let mut enter = g.ui.edit(id("ln", 0), q.take_left(110.0), &mut m.forms.link_name, g.ui.t("name"), 40);
    q.take_left(6.0);
    enter |= g.ui.edit(id("lu", 0), q, &mut m.forms.link, "https://", 500);
    let t = m.forms.link.trim();
    let ok = ["https://", "http://", "ms-settings:"].iter().any(|p| t.starts_with(p) && t.len() > p.len());
    let c = g.ui.th.accent;
    if (g.ui.icon_button_with(id("la", 0), add, "plus", g.ui.t("add"), 15.0, c, ok) || enter) && ok {
        let target = std::mem::take(&mut m.forms.link).trim().to_owned();
        let name = std::mem::take(&mut m.forms.link_name).trim().to_owned();
        let name = if name.is_empty() { target.split("//").last().unwrap_or(&target).split('/').next().unwrap_or("").to_owned() } else { name };
        m.s.shortcuts.push(Shortcut { name, target, args: String::new(), track: false });
        g.dirty = true;
    }
}

fn pct(m: &Model) -> impl Fn(f32) -> String {
    let l = m.lang;
    move |v| hub_core::format::percent(v, l)
}

/// The shapes to choose from, each as a small picture.
fn looks(g: &mut Rows, m: &mut Model) {
    let (title, hint) = (g.ui.t("set.look"), g.ui.t("set.look.d"));
    let q = r(g.x, g.y, g.w, 154.0);
    g.y += q.h + 6.0;
    g.n += 1;
    let th = g.ui.th;
    g.ui.p.fill(q, 10.0, th.surface);
    g.ui.p.stroke(q, 10.0, 1.0, th.border);
    g.ui.label(r(q.x + 16.0, q.y + 8.0, q.w - 32.0, 20.0), title);
    g.ui.caption(r(q.x + 16.0, q.y + 28.0, q.w - 32.0, 18.0), hint);
    let step = (q.w - 24.0) / Look::ALL.len() as f32;
    let dark = hub_core::theme::Color::hex(0x0B0C0E);
    let light = hub_core::theme::Color::hex(0xF4F5F7);
    let tones = [0xA94F45, 0x23605F].map(hub_core::theme::Color::hex);
    for (i, (look, key)) in Look::ALL.into_iter().zip(["look.classic", "look.notch", "look.notch_cover", "look.bubbles", "look.cover"]).enumerate() {
        let c = r(q.x + 12.0 + i as f32 * step, q.y + 54.0, step, 92.0).inset(4.0);
        let on = m.s.look == look;
        let name = g.ui.t(key);
        if g.ui.hit_role(id("look", i), c, name, 9.0, Role::Tab, on) && !on {
            m.s.look = look;
            g.dirty = true;
        }
        let s = r(c.x + 5.0, c.y + 5.0, c.w - 10.0, 52.0);
        g.ui.p.fill(s, 6.0, th.accent.alpha(if th.high_contrast { 0.0 } else { 0.28 }));
        g.ui.p.stroke(s, 6.0, 1.0, th.border);
        let w = (s.w * 0.56).min(64.0);
        let b = if look.notch() { r(s.cx() - w / 2.0, s.y, w, 14.0) } else { r(s.cx() - w / 2.0, s.y + 8.0, w, 16.0) };
        let (rad, ear) = if look.notch() { (7.0, 6.0) } else { (8.0, -8.0) };
        if let Some(o) = g.ui.p.outline(b, rad, ear, Dock::Top) {
            if look.cover() {
                g.ui.p.blend_shape(&o, b, tones, 1.0);
            } else {
                g.ui.p.fill_shape(&o, dark);
            }
        }
        g.ui.p.fill(r(b.x + 8.0, b.cy() - 1.5, w - 16.0, 3.0), 1.5, light.alpha(0.8));
        if look == Look::Bubbles {
            for x in [b.x - 14.0, b.right() + 3.0] {
                g.ui.p.fill(r(x, b.cy() - 5.5, 11.0, 11.0), 5.5, dark);
            }
        }
        if on {
            g.ui.p.stroke(s.inset(-2.0), 8.0, 2.0, th.accent);
        }
        g.ui.p.text(r(c.x, s.bottom() + 5.0, c.w, 20.0), name, Font::Caption, if on { th.text } else { th.text2 }, Al::Center);
    }
}

fn appearance(g: &mut Rows, m: &mut Model) {
    let p = pct(m);
    looks(g, m);
    g.choice("set.theme", &mut m.s.appearance, &[(Appearance::Dark, "theme.dark"), (Appearance::Light, "theme.light"), (Appearance::System, "system")]);
    let mut q = g.row("set.accent", ACCENTS.len() as f32 * 34.0);
    for (i, a) in ACCENTS.iter().enumerate() {
        let c = q.take_left(34.0).center(28.0, 28.0);
        let on = m.s.accent.eq_ignore_ascii_case(a);
        let col = hub_core::theme::Color::parse(a).unwrap_or(g.ui.th.accent);
        let name = format!("{} {}", g.ui.t("set.accent"), g.ui.t(&format!("accent.{i}")));
        let hit = g.ui.hit_role(id("accent", i), c, &name, 14.0, Role::Tab, on);
        g.ui.tip();
        if hit {
            m.s.accent = (*a).into();
            g.dirty = true;
        }
        g.ui.p.fill(c.center(18.0, 18.0), 9.0, col);
        if on {
            g.ui.p.stroke(c.center(26.0, 26.0), 13.0, 2.0, g.ui.th.text);
        }
    }
    g.toggle("set.media_accent", &mut m.s.media_accent);
    g.slider("set.opacity", &mut m.s.opacity, 0.6, 1.0, 0.05, &p);
    g.slider("set.scale", &mut m.s.scale, 0.75, 2.0, 0.05, &p);
    let px = |v: f32| format!("{v:.0}");
    g.slider("set.width", &mut m.s.idle_width, 90.0, 260.0, 5.0, px);
    g.slider("set.radius", &mut m.s.radius, 8.0, 32.0, 1.0, px);
    g.slider("set.shadow", &mut m.s.shadow, 0.0, 1.0, 0.05, &p);
    g.choice("set.idle", &mut m.s.idle, &[(IdleContent::LastTab, "idle.last"), (IdleContent::Time, "idle.time"), (IdleContent::DateTime, "idle.datetime"), (IdleContent::Icon, "idle.icon")]);
    g.section("set.motion");
    let l = m.lang;
    g.slider("set.speed", &mut m.s.speed, 0.5, 2.0, 0.1, |v| format!("{}×", hub_core::format::decimal(v as f64, 1, l)));
    g.toggle("set.reduced", &mut m.s.reduced_motion);
}

fn position(g: &mut Rows, m: &mut Model) {
    let mons = win::monitors();
    let mut items: Vec<(MonitorChoice, String)> = vec![(MonitorChoice::Primary, g.ui.t("mon.primary").into()), (MonitorChoice::Active, g.ui.t("mon.active").into())];
    if mons.len() > 1 {
        items.extend(mons.iter().take(4).enumerate().map(|(i, x)| (MonitorChoice::Named(x.name.clone()), (i + 1).to_string())));
    }
    let names: Vec<&str> = items.iter().map(|i| i.1.as_str()).collect();
    let w = names.iter().map(|n| g.ui.p.g.measure(n, Font::Body) + 26.0).fold(40.0, f32::max) * names.len() as f32;
    let q = g.row("set.monitor", w.min(400.0));
    let cur = items.iter().position(|i| i.0 == m.s.monitor).unwrap_or(0);
    if let Some(i) = g.ui.segmented(id("set.monitor", 0), q, &names, cur) {
        m.s.monitor = items[i].0.clone();
        g.dirty = true;
    }
    g.choice("set.dock", &mut m.s.dock, &[(Dock::Left, "align.left"), (Dock::Top, "dock.top"), (Dock::Right, "align.right"), (Dock::Free, "dock.free")]);
    let px = |v: f32| format!("{v:.0} px");
    if m.s.dock.side() {
        let p = pct(m);
        g.slider("set.along", &mut m.s.along, 0.0, 1.0, 0.01, p);
    } else {
        if m.s.dock == Dock::Free {
            let p = pct(m);
            g.slider("set.height", &mut m.s.along, 0.0, 1.0, 0.01, p);
        } else {
            g.choice("set.align", &mut m.s.align, &[(Align::Left, "align.left"), (Align::Center, "align.center"), (Align::Right, "align.right")]);
        }
        // Everywhere the hub can be dragged to.
        let half = mons.iter().map(|x| x.work.w as f32 * 48.0 / x.dpi as f32).fold(400.0, f32::max).round();
        let mut f = m.s.offset_x as f32;
        g.slider("set.dx", &mut f, -half, half, 1.0, px);
        m.s.offset_x = f as i32;
    }
    if m.s.dock != Dock::Free && !m.s.look.notch() {
        let mut f = m.s.offset_y as f32;
        g.slider("set.dy", &mut f, 0.0, 200.0, 1.0, px);
        m.s.offset_y = f as i32;
    }
    g.choice("set.fullscreen", &mut m.s.fullscreen, &[(Fullscreen::Notify, "fs.notify"), (Fullscreen::Hide, "fs.hide"), (Fullscreen::Show, "fs.show")]);
    g.choice("set.through", &mut m.s.through, &[(Through::Games, "fs.games"), (Through::Always, "fs.always"), (Through::Never, "fs.never")]);
}

fn activities(g: &mut Rows, m: &mut Model) {
    g.section("set.widgets");
    let n = m.s.widgets.len();
    for i in 0..n {
        let w = m.s.widgets[i];
        let d = w.id.descriptor();
        let name = g.ui.t(&format!("widget.{}", d.key));
        let absent = d.requires == Requires::Battery && m.battery.is_none();
        let desc = if absent { g.ui.t("battery.absent") } else { g.ui.t(&format!("widget.{}.desc", d.key)) };
        let mut q = g.row_text(name, desc, 236.0);
        let mut on = w.enabled;
        if g.ui.toggle(id("w.on", i), q.take_right(46.0), name, &mut on) {
            m.s.widgets[i].enabled = on;
            if on && w.id == WidgetId::Notifications {
                m.go(Cmd::ToastAccess);
            }
            g.dirty = true;
        }
        let c = g.ui.th.text;
        if g.ui.icon_button_with(id("w.dn", i), q.take_right(30.0), "chevron-down", g.ui.t("move_down"), 14.0, c, i + 1 < n) {
            m.s.widgets.swap(i, i + 1);
            g.dirty = true;
        }
        if g.ui.icon_button_with(id("w.up", i), q.take_right(30.0), "chevron-up", g.ui.t("move_up"), 14.0, c, i > 0) {
            m.s.widgets.swap(i, i - 1);
            g.dirty = true;
        }
        if d.has_panel {
            let shown = w.in_hub;
            if g.ui.icon_button_with(id("w.tab", i), q.take_right(30.0), if shown { "eye" } else { "eye-off" }, g.ui.t(if shown { "w.hide" } else { "w.show" }), 14.0,
                if shown { g.ui.th.accent } else { g.ui.th.muted }, true) {
                m.s.widgets[i].in_hub = !shown;
                g.dirty = true;
            }
        }
        if d.priority > 0 {
            let t = format!("{} {name}", g.ui.t("w.priority"));
            let a = g.ui.th.accent;
            if let Some(v) = g.ui.slider(id("w.pr", i), q, w.priority as f32, 0.0, 100.0, &t, &w.priority.to_string(), a) {
                m.s.widgets[i].priority = v.round() as i32;
                g.dirty = true;
            }
        }
    }
    g.section("set.behaviour");
    let s = g.ui.t("unit.s");
    g.slider_u("set.expire", &mut m.s.expire_secs, 2, 30, 1, |v| format!("{v:.0} {s}"));
    g.toggle("set.auto_expand", &mut m.s.auto_expand);
    g.toggle("set.visualizer", &mut m.s.visualizer);
    let mut low = m.s.low_battery as u32;
    if m.battery.is_some() {
        let p = pct(m);
        g.slider_u("set.low", &mut low, 5, 50, 1, |v| p(v / 100.0));
        m.s.low_battery = low as u8;
    }
    let min = g.ui.t("unit.min");
    g.slider_u("set.focus", &mut m.s.focus_minutes, 5, 120, 5, |v| format!("{v:.0} {min}"));
    g.slider_u("set.break", &mut m.s.break_minutes, 1, 30, 1, |v| format!("{v:.0} {min}"));
    g.section("widget.notifications");
    g.toggle("dnd", &mut m.s.dnd);
    g.slider_u("set.notify", &mut m.s.notify_secs, 2, 30, 1, |v| format!("{v:.0} {s}"));
    let before = m.s.sound;
    g.choice("set.sound", &mut m.s.sound, &[(Sound::Bling, "snd.bling"), (Sound::Glass, "snd.glass"), (Sound::Drop, "snd.drop"), (Sound::Pop, "snd.pop"), (Sound::Off, "snd.off")]);
    if m.s.sound != before {
        sound::play(m.s.sound, m.s.sound_volume);
    }
    if m.s.sound != Sound::Off {
        let p = pct(m);
        g.slider("set.sound_volume", &mut m.s.sound_volume, 0.05, 1.0, 0.05, p);
        if g.buttons("set.sound_test", &["snd.play"]).is_some() {
            sound::play(m.s.sound, m.s.sound_volume);
        }
        g.toggle("set.sounds", &mut m.s.sounds);
    }
    // The packaged version cannot change these settings of Windows, only lead there.
    if m.s.on(WidgetId::Notifications) && win::packaged() {
        // Windows 10 has the same switch under another name and on another page.
        let (k, page) = if win::windows_10() { ("set.banners10", "ms-settings:quiethours") } else { ("set.banners", "ms-settings:notifications") };
        if g.buttons(k, &["set.banners.open"]).is_some() {
            m.go(Cmd::Launch(page.into(), String::new(), false, g.ui.t("set.banners.open").into()));
        }
    } else if m.s.on(WidgetId::Notifications) {
        g.toggle("set.only_hub", &mut m.s.only_hub);
        if m.s.only_hub && quiet::state() == quiet::State::Failed {
            g.ui.caption(r(g.x + 16.0, g.y, g.w - 32.0, 18.0), g.ui.t("quiet.failed"));
            g.y += 24.0;
        }
    }
    g.list("set.priority_apps", &mut m.s.notify_priority, None);
    g.list("set.blocked_apps", &mut m.s.notify_blocked, Some(&mut m.forms.block));
}

fn interaction(g: &mut Rows, m: &mut Model) {
    g.choice("set.click", &mut m.s.click, &[(ClickAction::Expand, "click.expand"), (ClickAction::Panel, "click.panel")]);
    g.toggle("set.hover", &mut m.s.hover_expand);
    if m.s.hover_expand {
        g.slider_u("set.delay", &mut m.s.hover_delay, 100, 2000, 50, |v| format!("{v:.0} ms"));
    }
    g.toggle("set.outside", &mut m.s.outside_click);
    g.section("set.keys");
    for (i, k) in ["key.hub", "key.clip", "key.hide"].into_iter().enumerate() {
        let cur = match i { 0 => m.s.hotkey_hub.clone(), 1 => m.s.hotkey_clipboard.clone(), _ => m.s.hotkey_hide.clone() };
        let capturing = m.forms.capture == Some(i);
        let label = if capturing { g.ui.t("key.press").to_owned() } else if cur.is_empty() { g.ui.t("key.none").into() } else { cur.clone() };
        let (name, desc) = (g.ui.t(k), if m.hotkey_errors[i] { g.ui.t("key.taken") } else { "" });
        let mut q = g.row_text(name, desc, 236.0);
        let clear = q.take_right(32.0);
        q.w -= 6.0;
        if g.ui.button(id("key", i), q, &label, capturing) {
            m.forms.capture = if capturing { None } else { Some(i) };
        }
        let c = g.ui.th.text2;
        if g.ui.icon_button_with(id("keyx", i), clear, "x", g.ui.t("key.clear"), 14.0, c, !cur.is_empty()) {
            set_hotkey(m, i, String::new());
            g.dirty = true;
        }
    }
}

pub fn set_hotkey(m: &mut Model, i: usize, v: String) {
    match i {
        0 => m.s.hotkey_hub = v,
        1 => m.s.hotkey_clipboard = v,
        _ => m.s.hotkey_hide = v,
    }
}
/// Applies a key press to the field that is waiting for one.
pub fn captured(m: &mut Model, h: Hotkey) -> bool {
    let Some(i) = m.forms.capture.filter(|_| h.valid()) else { return false };
    set_hotkey(m, i, h.to_string());
    m.forms.capture = None;
    m.go(Cmd::Apply);
    true
}

fn privacy(g: &mut Rows, m: &mut Model) {
    g.section("widget.clipboard");
    let mut on = m.s.on(WidgetId::Clipboard);
    if g.toggle("pr.clip", &mut on) {
        m.s.widget_mut(WidgetId::Clipboard).enabled = on;
    }
    if on {
        g.toggle("pr.private", &mut m.s.private_mode);
        g.toggle("pr.images", &mut m.s.clip_images);
        g.slider_u("pr.limit", &mut m.s.clip_limit, 10, 500, 10, |v| format!("{v:.0}"));
        let d = g.ui.t("unit.days");
        g.slider_u("pr.days", &mut m.s.clip_days, 1, 90, 1, |v| format!("{v:.0} {d}"));
        g.list("pr.exclude", &mut m.s.clip_excluded, Some(&mut m.forms.exclude));
        if g.buttons("pr.clear", &["clip.clear"]).is_some() {
            m.go(Cmd::ClipClear);
        }
    }
    g.section("widget.notifications");
    let mut on = m.s.on(WidgetId::Notifications);
    if g.toggle("pr.notify", &mut on) {
        m.s.widget_mut(WidgetId::Notifications).enabled = on;
        if on {
            m.go(Cmd::ToastAccess);
        }
    }
    if on {
        let k = match m.access {
            Access::Allowed => "nt.ok",
            Access::Denied => "nt.denied",
            Access::Unavailable => "nt.unavailable",
            Access::Unknown => "nt.ask",
        };
        g.ui.caption(r(g.x + 16.0, g.y, g.w - 32.0, 18.0), g.ui.t(k));
        g.y += 24.0;
        g.toggle("pr.sensitive", &mut m.s.hide_sensitive);
    }
    g.section("pr.data");
    g.toggle("pr.shelf", &mut m.s.shelf_persist);
    g.toggle("pr.log", &mut m.s.logging);
    confirm(g, m, "pr.wipe", "pr.wipe.go", "data", Cmd::ClearData);
}

fn confirm(g: &mut Rows, m: &mut Model, k: &str, button: &str, tag: &'static str, c: Cmd) {
    if m.forms.confirm == Some(tag) {
        match g.buttons(k, &["confirm", "cancel"]) {
            Some(0) => {
                m.forms.confirm = None;
                m.go(c);
            }
            Some(_) => m.forms.confirm = None,
            None => {}
        }
    } else if g.buttons(k, &[button]).is_some() {
        m.forms.confirm = Some(tag);
    }
}

fn advanced(g: &mut Rows, m: &mut Model) {
    let l = m.lang;
    g.slider_u("adv.refresh", &mut m.s.refresh_ms, 500, 10_000, 250, |v| format!("{} {}", hub_core::format::decimal(v as f64 / 1000.0, 2, l), hub_core::i18n::tr(l, "unit.s")));
    if g.buttons("adv.logs", &["adv.logs.open"]).is_some() {
        m.go(Cmd::OpenLogs);
    }
    match g.buttons("adv.transfer", &["adv.export", "adv.import"]) {
        Some(0) => m.go(Cmd::Export),
        Some(_) => m.go(Cmd::Import),
        None => {}
    }
    if let Some(("import", e)) = m.forms.error.clone() {
        let c = g.ui.th.error;
        g.ui.text(r(g.x + 16.0, g.y, g.w - 32.0, 18.0), &e, Font::Caption, c, Al::Left);
        g.y += 24.0;
    }
    confirm(g, m, "adv.reset", "adv.reset.go", "reset", Cmd::ResetSettings);
}

fn updates(g: &mut Rows, m: &mut Model) {
    use crate::update::State;
    let (text, buttons): (String, &[&str]) = match m.update {
        State::None => {
            g.row("ab.update", 0.0);
            return;
        }
        State::Unknown => (String::new(), &["up.look"]),
        State::Looking => (g.ui.t("up.looking").into(), &[]),
        State::Current => (g.ui.t("up.current").into(), &["up.look"]),
        State::Available => (g.ui.t("up.new").into(), &["up.go"]),
        State::Installing(p) => (g.ui.t("up.installing").replace("{}", &hub_core::format::percent(p, m.lang)), &["up.store"]),
        State::Failed => (g.ui.t("up.failed").into(), &["up.store", "up.look"]),
    };
    let w: Vec<f32> = buttons.iter().map(|b| g.ui.button_width(g.ui.t(b), false)).collect();
    let mut q = g.row_text(g.ui.t("ab.update"), &text, w.iter().map(|w| w + 8.0).sum::<f32>());
    for (b, w) in buttons.iter().zip(w) {
        q.take_left(8.0);
        if g.ui.button(id(b, 0), q.take_left(w), g.ui.t(b), *b == "up.go") {
            m.go(match *b {
                "up.go" => Cmd::UpdateInstall,
                "up.store" => Cmd::Launch(crate::update::PAGE.into(), String::new(), false, "Microsoft Store".into()),
                _ => Cmd::UpdateLook,
            });
        }
    }
    g.toggle("ab.update.auto", &mut m.s.update_check);
}

fn about(g: &mut Rows, m: &mut Model) {
    let q = r(g.x, g.y, 64.0, 64.0);
    mark(g.ui, q);
    g.ui.text(r(q.right() + 18.0, q.y + 8.0, 400.0, 28.0), brand::PRODUCT, Font::Heading, g.ui.th.text, Al::Left);
    let v = format!("{} {}  ·  {}", g.ui.t("ab.version"), brand::VERSION, env!("BUILD_INFO"));
    g.ui.caption(r(q.right() + 18.0, q.y + 36.0, 400.0, 18.0), &v);
    g.y += 80.0;
    g.row_text(g.ui.t("ab.system"), &win::windows_version(), 0.0);
    updates(g, m);
    if g.buttons("ab.support", &["ab.open"]).is_some() {
        m.go(Cmd::Launch(brand::SUPPORT_URL.into(), String::new(), false, brand::PRODUCT.into()));
    }
    g.section("ab.licenses");
    let t = include_str!("../../../THIRD-PARTY-NOTICES.md");
    for l in t.lines().filter_map(|l| l.strip_prefix("- ")) {
        let (name, lic) = l.split_once(" — ").unwrap_or((l, ""));
        g.ui.caption(r(g.x + 16.0, g.y, g.w * 0.5, 20.0), name);
        g.ui.text(r(g.x + g.w * 0.5, g.y, g.w * 0.5 - 16.0, 20.0), lic, Font::Caption, g.ui.th.muted, Al::Right);
        g.y += 21.0;
    }
}

/// The product mark drawn from the same geometry as the icon.
pub fn mark(ui: &Ui, q: R) {
    let k = q.w / 64.0;
    let white = hub_core::theme::Color::hex(0xF4F5F7);
    ui.p.fill(q, 16.0 * k, hub_core::theme::Color::hex(0x111316));
    ui.p.fill(r(q.x + 11.0 * k, q.y + 15.0 * k, 42.0 * k, 17.0 * k), 8.5 * k, white);
    ui.p.fill(r(q.x + 25.5 * k, q.y + 37.0 * k, 13.0 * k, 13.0 * k), 6.5 * k, hub_core::theme::Color::hex(0x8DA8F8));
}

fn intro(ui: &mut Ui, m: &mut Model, st: &mut State, q: R) {
    const STEPS: usize = 4;
    let step = st.intro.unwrap_or(0);
    let c = r(q.cx() - 260.0, q.y + 36.0, 520.0, q.h - 36.0);
    let foot = r(c.x, q.bottom() - 64.0, c.w, 36.0);
    let title = ui.t(["in.0", "in.1", "in.2", "in.3"][step]).replace("{}", brand::PRODUCT);
    let text = ui.t(["in.0.d", "in.1.d", "in.2.d", "in.3.d"][step]);
    // The picture is the real capsule style at the current theme, not an image.
    let stage = r(c.x, c.y, c.w, 150.0);
    ui.p.fill(stage, 18.0, ui.th.surface2);
    match step {
        0 => mark(ui, stage.center(76.0, 76.0)),
        1 => {
            for (i, (w, h)) in [(110.0, 24.0), (180.0, 32.0), (260.0, 54.0)].into_iter().enumerate() {
                let y = stage.y + [16.0, 48.0, 88.0][i];
                ui.p.fill(r(stage.cx() - w / 2.0, y, w, h), h.min(36.0) / 2.0, ui.th.background);
                ui.p.fill(r(stage.cx() - w / 2.0 + 12.0, y + h / 2.0 - 4.0, 8.0, 8.0), 4.0, ui.th.accent);
                ui.p.fill(r(stage.cx() - w / 2.0 + 28.0, y + h / 2.0 - 2.0, w - 46.0, 4.0), 2.0, ui.th.text.alpha(0.22));
            }
        }
        2 => ui.p.icon(stage, "shield", 54.0, ui.th.accent),
        _ => ui.p.icon(stage, "keyboard", 54.0, ui.th.accent),
    }
    ui.text(r(c.x, c.y + 170.0, c.w, 30.0), &title, Font::Heading, ui.th.text, Al::Left);
    let h = ui.para(r(c.x, c.y + 204.0, c.w, 80.0), text, Font::Body, ui.th.text2);
    let mut g = Rows { x: c.x, y: c.y + 220.0 + h, w: c.w, dirty: false, n: 0, ui };
    match step {
        0 => language(&mut g, m),
        2 => {
            for (k, w) in [("in.clip", WidgetId::Clipboard), ("in.notify", WidgetId::Notifications)] {
                let mut on = m.s.on(w);
                if g.toggle(k, &mut on) {
                    m.s.widget_mut(w).enabled = on;
                    if on && w == WidgetId::Notifications {
                        m.go(Cmd::ToastAccess);
                    }
                }
            }
        }
        3 => {
            let keys = [(m.s.hotkey_hub.clone(), "key.hub"), (m.s.hotkey_clipboard.clone(), "key.clip")];
            for (k, t) in keys {
                let q = g.row_text(g.ui.t(t), "", 180.0);
                let c = g.ui.th.text;
                g.ui.text(q, &k, Font::BodyStrong, c, Al::Right);
            }
            autostart(&mut g, m);
        }
        _ => {}
    }
    if g.dirty {
        m.go(Cmd::Apply);
    }
    for i in 0..STEPS {
        let w = if i == step { 18.0 } else { 6.0 };
        let x = foot.x + i as f32 * 12.0 + if i > step { 12.0 } else { 0.0 };
        ui.p.fill(r(x, foot.cy() - 3.0, w, 6.0), 3.0, if i == step { ui.th.accent } else { ui.th.text.alpha(0.25) });
    }
    let next = ui.t(if step + 1 == STEPS { "in.finish" } else { "in.next" });
    let w = ui.button_width(next, false).max(110.0);
    if ui.button(id("next", step), r(foot.right() - w, foot.y, w, 34.0), next, true) {
        if step + 1 == STEPS {
            st.intro = None;
            m.s.onboarded = true;
            m.go(Cmd::Apply);
            m.go(Cmd::Settings(Some(usize::MAX)));
        } else {
            st.intro = Some(step + 1);
        }
    }
    if step > 0 && ui.button(id("back", step), r(foot.right() - w - 98.0, foot.y, 90.0, 34.0), ui.t("in.back"), false) {
        st.intro = Some(step - 1);
    }
}
