//! Content of the capsule in every state, and of each widget panel.
use crate::{gfx::*, model::*, ui::*, win};
use hub_core::{clipboard::Content, config::IdleContent, datetime::{Date, DateTime}, discord::{Person, Voice}, format as f, machine::HubState, shelf::Info,
    theme::Color, timers::Kind, transfer::{Collision, Op}, widgets::WidgetId};

pub const TABS_H: f32 = 34.0;
const PAD: f32 = 14.0;

/// Width of the capsule at the left or right edge.
const UPRIGHT: f32 = 46.0;

pub fn size(m: &Model, s: HubState, measure: &dyn Fn(&str, Font) -> f32) -> (f32, f32) {
    match s {
        HubState::Idle | HubState::DoNotDisturb | HubState::Compact | HubState::Multiple if m.dock.side() => {
            let bits = upright_bits(m, s);
            let content = bits.iter().map(|b| b.height() + BIT_GAP).sum::<f32>() - BIT_GAP + 24.0;
            let other = if upright_other(m, s).is_some() { 34.0 } else { 0.0 };
            // The width chosen for the lying capsule becomes the length of the standing one.
            let least = if matches!(s, HubState::Idle | HubState::DoNotDisturb) && m.s.idle != IdleContent::Icon { m.s.idle_width * 0.5 } else { 52.0 };
            (UPRIGHT, (content + other).max(least))
        }
        HubState::Hidden | HubState::Suppressed => (60.0, 30.0),
        HubState::Idle | HubState::DoNotDisturb => {
            let base = m.s.idle_width;
            let extra = if m.acts.is_empty() { 0.0 } else { 30.0 };
            match m.s.idle {
                IdleContent::LastTab => match m.glance_tab() {
                    Some(WidgetId::System) => (base.max(206.0) + extra, 30.0),
                    Some(w) => (base.max(measure(&glance_text(m, w).1, Font::BodyStrong).min(220.0) + 66.0) + extra, 30.0),
                    None => (base, 30.0),
                },
                IdleContent::Icon => (64.0, 30.0),
                IdleContent::Time => (base, 30.0),
                IdleContent::DateTime => (base.max(measure(&idle_text(m), Font::BodyStrong) + 64.0), 30.0),
            }
        }
        HubState::Compact => (250.0, 40.0 + faces_height(m)),
        HubState::Multiple => (286.0, 40.0 + faces_height(m)),
        HubState::Expanded => (350.0, match m.acts.primary().map(|a| a.widget) {
            Some(WidgetId::Media) if m.player_volume().is_some() => 158.0,
            Some(WidgetId::Media) => 124.0,
            Some(WidgetId::Discord) => 104.0 + faces_height(m),
            _ => 104.0,
        }),
        HubState::Notification if m.notices.front().is_some_and(|n| n.update) => (350.0, 122.0),
        HubState::Notification => (350.0, if m.notices.front().is_some_and(|n| !n.body.is_empty()) { 80.0 } else { 58.0 }),
        HubState::DragDrop => (280.0, 84.0),
        HubState::Panel(w) => (
            408.0,
            TABS_H + 2.0 * PAD + 4.0
                + match w {
                    WidgetId::Quick => 162.0 + 60.0 * (m.s.shortcuts.len() / 5 + 1).min(3) as f32,
                    WidgetId::Media => {
                        172.0 + if m.media.sessions.len() > 1 { 40.0 } else { 0.0 } + if m.player_volume().is_some() { 40.0 } else { 0.0 }
                    }
                    WidgetId::Discord => match m.voice() {
                        Some(v) if m.forms.sounds && !v.sounds.is_empty() => (90.0 + 38.0 * v.sounds.len().div_ceil(3) as f32).min(320.0),
                        Some(v) => v.channel.as_ref().map_or(120.0, |c| (90.0 + 32.0 * c.people.len().max(1) as f32).min(320.0)),
                        None => 210.0,
                    },
                    WidgetId::Audio => (158.0 + 40.0 * m.audio.apps.len().max(1) as f32).min(340.0),
                    WidgetId::Timers => if m.timers.list.is_empty() { 252.0 } else { 330.0 },
                    WidgetId::System => 236.0,
                    WidgetId::Calendar => if m.reminders.items.is_empty() { 306.0 } else { 380.0 },
                    WidgetId::Transfers => if work_empty(m) { 180.0 } else { 300.0 },
                    WidgetId::Shelf if m.shelf.items.is_empty() => 210.0,
                    _ => 320.0,
                },
        ),
    }
}

fn work_empty(m: &Model) -> bool {
    m.transfers.is_empty() && m.downloads.is_empty() && m.tasks.is_empty()
}

fn idle_text(m: &Model) -> String {
    let (t, _) = win::local();
    let c = f::time(t.h, t.min, m.h24);
    if m.s.idle == IdleContent::DateTime { format!("{}  ·  {c}", f::date_short(t.date, m.lang)) } else { c }
}

/// Text for screen readers when the capsule changes.
pub fn describe(m: &Model, s: HubState) -> String {
    match s {
        HubState::Notification => m.notices.front().map(|n| format!("{} {} {}", n.source, n.title, n.body)).unwrap_or_default(),
        _ => String::new(),
    }
}

pub fn draw(ui: &mut Ui, m: &mut Model, s: HubState, q: R) {
    match s {
        HubState::Hidden | HubState::Suppressed => {}
        HubState::Idle | HubState::DoNotDisturb | HubState::Compact | HubState::Multiple if m.dock.side() => upright(ui, m, s, q),
        HubState::Idle | HubState::DoNotDisturb => idle(ui, m, q),
        HubState::Compact | HubState::Multiple => compact(ui, m, q),
        HubState::Expanded => expanded(ui, m, q),
        HubState::Notification => notice(ui, m, q),
        HubState::DragDrop => {
            let i = q.inset(8.0);
            ui.p.stroke(i, 16.0, 1.5, ui.th.accent.alpha(0.7));
            ui.p.icon(r(i.x, i.y + 8.0, i.w, 24.0), "inbox", 22.0, ui.th.accent);
            let t = ui.t("shelf.drop");
            ui.text(r(i.x, i.y + 36.0, i.w, 22.0), t, Font::BodyStrong, ui.th.text, Al::Center);
        }
        HubState::Panel(w) => panel(ui, m, w, q),
    }
}

fn glance_text(m: &Model, w: WidgetId) -> (&'static str, String) {
    match w {
        WidgetId::Audio => m.audio.output.as_ref().map_or(("volume-x", String::new()), |o| {
            (volume_icon(o), if o.muted { m.t("muted").to_owned() } else { f::percent(o.volume, m.lang) })
        }),
        WidgetId::Media => m.media.now().map_or(("music", String::new()), |s| (if s.playing { "music" } else { "pause" }, s.title.clone())),
        WidgetId::Notifications => ("bell", m.t("nt.count").replace("{}", &m.toasts.len().to_string())),
        _ => {
            let (t, _) = win::local();
            ("calendar", format!("{}  ·  {}", f::date_short(t.date, m.lang), f::time(t.h, t.min, m.h24)))
        }
    }
}

fn glance_name(m: &Model, w: WidgetId) -> String {
    match (w, &m.sample) {
        (WidgetId::System, Some(s)) => format!("{} {}, {} {}", m.t("sys.cpu"), f::percent(s.cpu, m.lang), m.t("sys.mem"),
            f::percent(s.mem_used as f32 / s.mem_total.max(1) as f32, m.lang)),
        (WidgetId::System, None) => m.t("widget.system").to_owned(),
        _ => glance_text(m, w).1,
    }
}

/// The last tab in one line. An activity running meanwhile is one click away.
fn glance(ui: &mut Ui, m: &mut Model, w: WidgetId, mut q: R) {
    let th = ui.th;
    let name = glance_name(m, w);
    ui.hit_all(id("idle", 0), q, &name, m.s.radius);
    if let Some(a) = m.acts.primary().map(|a| a.widget) {
        let c = q.take_right(32.0).center(24.0, 24.0);
        ui.p.fill(c, 12.0, th.elevated);
        let name = format!("{}: {}", ui.t("open_activity"), ui.t(&format!("widget.{}", a.descriptor().key)));
        let hit = ui.icon_button_with(id("other", 0), c, a.descriptor().icon, &name, 12.0, th.text2, true);
        if hit {
            m.go(Cmd::Open(a));
        }
    }
    let mut b = q;
    b.x += 12.0;
    b.w -= 24.0;
    if m.s.dnd {
        ui.p.icon(b.take_left(16.0), "moon", 12.0, th.accent);
        b.take_left(4.0);
    }
    if w == WidgetId::System {
        let l = m.lang;
        let s = m.sample.as_ref();
        let mem = s.map(|s| s.mem_used as f32 / s.mem_total.max(1) as f32);
        let half = b.w / 2.0;
        for (i, (k, v)) in [("sys.cpu.short", s.map(|s| s.cpu)), ("sys.mem.short", mem)].into_iter().enumerate() {
            let mut c = b.take_left(half);
            let a = ui.anim(id("glance", i), 2, v.unwrap_or(0.0), ui.motion.content());
            let col = if v.is_some_and(|v| v > 0.9) { th.warning } else { th.accent };
            ui.p.ring(c.take_left(14.0).center(14.0, 14.0), 2.5, a, th.text.alpha(0.16), col);
            c.take_left(6.0);
            let t = ui.t(k);
            let n = ui.p.g.measure(t, Font::Caption) + 4.0;
            ui.p.text(c.take_left(n), t, Font::Caption, th.text2, Al::Left);
            ui.p.text(c, &v.map_or("–".into(), |v| f::percent(v, l)), Font::BodyStrong, th.text, Al::Left);
        }
        return;
    }
    let (icon, text) = glance_text(m, w);
    let n = (ui.p.g.measure(&text, Font::BodyStrong) + 2.0).min(b.w - 22.0);
    let mut c = b.center(n + 22.0, b.h);
    ui.p.icon(c.take_left(16.0), icon, 14.0, th.accent);
    c.take_left(6.0);
    ui.p.text(c, &text, Font::BodyStrong, th.text, Al::Left);
}

fn idle(ui: &mut Ui, m: &mut Model, q: R) {
    if let Some(w) = m.glance_tab() {
        return glance(ui, m, w, q);
    }
    let c = ui.th.text2;
    let mut left = q.inset(0.0).take_left(30.0);
    left.x += 2.0;
    if m.s.dnd {
        ui.p.icon(left, "moon", 13.0, ui.th.accent);
    }
    let mut right = q;
    let right = right.take_right(30.0);
    if m.audio.input.as_ref().is_some_and(|i| i.muted) && m.s.on(WidgetId::Audio) {
        ui.p.icon(right, "mic-off", 13.0, ui.th.error);
    }
    if m.s.idle == IdleContent::Icon {
        if !m.s.dnd {
            // The product mark: a capsule and its droplet.
            let a = q.center(14.0, 5.0);
            ui.p.fill(r(a.x, a.y - 2.5, a.w, a.h), 2.5, c);
            ui.p.fill(r(q.cx() - 2.0, q.cy() + 1.8, 4.0, 4.0), 2.0, ui.th.accent);
        }
        let n = ui.t("open_hub");
        ui.hit_all(id("idle", 0), q, n, m.s.radius);
    } else {
        let s = idle_text(m);
        ui.p.text(q, &s, Font::BodyStrong, ui.th.text, Al::Center);
        ui.hit_all(id("idle", 0), q, &s, m.s.radius);
    }
}

fn wave(ui: &Ui, m: &Model, q: R, c: Color) {
    // Recent real peak levels, newest in the middle; silence is a row of dots.
    let n = 5;
    let w = q.w / (n as f32 * 2.0 - 1.0);
    for i in 0..n {
        let d = (i - n / 2_i32).unsigned_abs() as usize;
        let v = m.peaks.iter().rev().nth(d * 2).copied().unwrap_or(0.0);
        let h = (w + (q.h - w) * v.powf(0.7) * (1.0 - 0.16 * d as f32)).min(q.h);
        ui.p.fill(r(q.x + i as f32 * 2.0 * w, q.cy() - h / 2.0, w, h), w / 2.0, c);
    }
}

pub fn wave_visible(m: &Model, s: HubState) -> bool {
    let media = |w: Option<WidgetId>| w == Some(WidgetId::Media);
    m.s.visualizer
        && m.media.now().is_some_and(|s| s.playing)
        && match s {
            HubState::Compact | HubState::Multiple | HubState::Expanded => media(m.acts.primary().map(|a| a.widget)),
            HubState::Panel(w) => w == WidgetId::Media,
            _ => false,
        }
}

pub fn media_color(ui: &Ui, m: &Model) -> Color {
    let art = m.media.now().and_then(|s| s.art.as_ref()).filter(|_| m.s.media_accent && !ui.th.high_contrast).and_then(|a| a.accent());
    match art {
        Some(c) if ui.th.dark => c,
        Some(c) => c.mix(Color::hex(0), 0.45),
        None => ui.th.accent,
    }
}

fn art(ui: &Ui, s: &Session, q: R, radius: f32) {
    match &s.art {
        Some(a) => ui.p.image(q, a, radius),
        None => {
            ui.p.fill(q, radius, ui.th.elevated);
            ui.p.icon(q, "music", q.h * 0.5, ui.th.text2);
        }
    }
}

fn battery_icon(b: &Battery) -> &'static str {
    match b.level {
        _ if b.plugged => "battery-charging",
        l if l > 0.8 => "battery-full",
        l if l > 0.35 => "battery-medium",
        _ => "battery-low",
    }
}
fn volume_icon(e: &Endpoint) -> &'static str {
    match e.volume {
        _ if e.muted => "volume-x",
        v if v < 0.01 => "volume",
        v if v < 0.5 => "volume-1",
        _ => "volume-2",
    }
}
pub fn timer_name(m: &Model, k: Kind, label: &str) -> String {
    if !label.is_empty() {
        return label.into();
    }
    m.t(match k { Kind::Countdown => "timer.one", Kind::Focus => "timer.focus", Kind::Break => "timer.break" }).into()
}

/// What the transfer widget should feature: progress (unless unknown), title, detail.
fn work(m: &Model) -> Option<(Option<f32>, String, String)> {
    for t in &m.transfers {
        if let JobState::Running(p, rate) = &t.state {
            let title = if p.files == 1 { p.current.clone() } else { m.t(if t.job.op == Op::Copy { "tr.copying" } else { "tr.moving" }).replace("{}", &p.files.to_string()) };
            let eta = rate.eta_secs(p.total - p.done).map(|s| f::duration(s, m.lang)).unwrap_or_default();
            return Some((Some(p.done as f32 / p.total.max(1) as f32), title, eta));
        }
    }
    if let Some(d) = m.downloads.iter().find(|d| matches!(d.state, DlState::Active | DlState::Waiting)) {
        return Some((d.total.map(|t| d.done as f32 / t.max(1) as f32), d.name.clone(), f::rate(d.rate, m.lang)));
    }
    m.tasks.first().map(|t| (None, t.name.clone(), f::clock((win::unix().saturating_sub(t.started)) / 1000)))
}

/// Room for the people below the name of their channel.
fn faces_height(m: &Model) -> f32 {
    let some = m.acts.primary().is_some_and(|a| a.widget == WidgetId::Discord) && m.voice().and_then(|v| v.channel.as_ref()).is_some_and(|c| !c.people.is_empty());
    if some { 36.0 } else { 0.0 }
}

pub fn people_visible(m: &Model, s: HubState) -> bool {
    match s {
        HubState::Panel(w) => w == WidgetId::Discord,
        HubState::Compact | HubState::Multiple | HubState::Expanded => faces_height(m) > 0.0,
        _ => false,
    }
}

/// How many of `n` people are drawn where `room` fit; the rest becomes a number.
fn faces_shown(n: usize, room: usize) -> usize {
    if n <= room { n } else { room.saturating_sub(1) }
}

/// One person: picture or initial, a ring while speaking, a mark while silent.
fn face(ui: &mut Ui, m: &mut Model, i: Id, p: &Person, q: R) {
    let th = ui.th;
    let round = q.w / 2.0;
    match m.face(p) {
        Some(im) => ui.p.image(q, &im, round),
        None => {
            ui.p.fill(q, round, th.elevated);
            let c: String = p.name.chars().find(|c| c.is_alphanumeric()).into_iter().flat_map(char::to_uppercase).collect();
            ui.p.text(q, &c, Font::Caption, th.text2, Al::Center);
        }
    }
    let a = ui.anim(i, 2, p.speaking as u8 as f32, ui.motion.content());
    if a > 0.0 {
        ui.p.stroke(q.inset(-2.0), round + 2.0, 2.0, th.success.fade(a));
    }
    if p.muted {
        let b = r(q.right() - 10.0, q.bottom() - 10.0, 13.0, 13.0);
        ui.p.fill(b, 6.5, th.background);
        ui.p.icon(b, if p.deaf { "headphone-off" } else { "mic-off" }, 9.0, th.error);
    }
}

/// The people in the voice channel side by side.
fn faces(ui: &mut Ui, m: &mut Model, q: R) {
    const SIZE: f32 = 24.0;
    const STEP: f32 = 32.0;
    let Some(c) = m.voice().and_then(|v| v.channel.clone()) else { return };
    let n = faces_shown(c.people.len(), ((q.w + STEP - SIZE) / STEP) as usize);
    let at = |i: usize| r(q.x + i as f32 * STEP, q.cy() - SIZE / 2.0, SIZE, SIZE);
    for (i, p) in c.people.iter().take(n).enumerate() {
        face(ui, m, id("face", i), p, at(i));
    }
    if n < c.people.len() {
        ui.text(at(n), &format!("+{}", c.people.len() - n), Font::Caption, ui.th.text2, Al::Center);
    }
}

fn compact(ui: &mut Ui, m: &mut Model, q: R) {
    let whole = q;
    let q = r(q.x, q.y, q.w, q.h - faces_height(m));
    let Some(a) = m.acts.primary().cloned() else { return };
    let others = m.acts.secondary().iter().map(|a| a.widget).collect::<Vec<_>>();
    let mut full = q;
    if let Some(&o) = others.first() {
        let mut c = full.take_right(38.0);
        c.w -= 4.0;
        let c = c.center(28.0, 28.0);
        ui.p.fill(c, 14.0, ui.th.elevated);
        let name = format!("{}: {}", ui.t("switch_activity"), ui.t(&format!("widget.{}", o.descriptor().key)));
        if ui.icon_button_with(id("other", 0), c, o.descriptor().icon, &name, 13.0, ui.th.text2, true) {
            m.acts.cycle(win::now());
        }
        if others.len() > 1 {
            ui.p.fill(r(c.right() - 7.0, c.y + 1.0, 7.0, 7.0), 3.5, ui.th.accent);
        }
        ui.hit(id("main", 0), r(full.x, full.y, full.w, whole.h), ui.t("open_activity"), 20.0);
    } else {
        ui.hit_all(id("main", 0), whole, ui.t("open_activity"), m.s.radius);
    }
    let mut b = r(full.x + 9.0, full.y, full.w - 9.0 - if others.is_empty() { 14.0 } else { 4.0 }, full.h);
    let lead = b.take_left(24.0).center(24.0, 24.0);
    b.take_left(9.0);
    let (th, lang) = (ui.th, m.lang);
    match a.widget {
        WidgetId::Media => {
            let Some(s) = m.media.now().cloned() else { return };
            art(ui, &s, lead, 7.0);
            let tail = b.take_right(24.0);
            let c = media_color(ui, m);
            if s.playing && m.s.visualizer {
                wave(ui, m, tail.center(22.0, 16.0), c);
            } else {
                ui.p.icon(tail, if s.playing { "play" } else { "pause" }, 14.0, th.text2);
            }
            b.w -= 8.0;
            let t = if s.artist.is_empty() { s.title } else { format!("{}  ·  {}", s.title, s.artist) };
            ui.text(b, &t, Font::BodyStrong, th.text, Al::Left);
        }
        WidgetId::Audio if a.key == "mic" => {
            let on = m.audio.input.as_ref().is_some_and(|i| !i.muted);
            ui.p.icon(lead, if on { "mic" } else { "mic-off" }, 16.0, if on { th.success } else { th.error });
            ui.text(b, ui.t(if on { "mic.on" } else { "mic.off" }), Font::BodyStrong, th.text, Al::Left);
        }
        WidgetId::Audio if a.key == "device" => {
            ui.p.icon(lead, "headphones", 16.0, th.accent);
            let n = m.audio.output.as_ref().map_or(ui.t("audio.none").to_owned(), |o| o.name.clone());
            ui.text(b, &n, Font::BodyStrong, th.text, Al::Left);
        }
        WidgetId::Audio => {
            let Some(o) = m.audio.output.clone() else { return };
            ui.p.icon(lead, volume_icon(&o), 16.0, th.text);
            let v = b.take_right(40.0);
            let s = if o.muted { ui.t("muted").to_owned() } else { f::percent(o.volume, lang) };
            ui.text(v, &s, Font::Caption, th.text2, Al::Right);
            b.w -= 6.0;
            ui.bar(id("osd", 0), b.center(b.w, 5.0), if o.muted { 0.0 } else { o.volume }, th.accent, ui.t("volume"));
        }
        WidgetId::Timers => {
            let now = win::unix();
            let sw = &m.timers.stopwatch;
            if let Some(t) = m.timers.featured(now) {
                let c = if t.kind == Kind::Break { th.success } else { th.accent };
                ui.p.ring(lead.center(20.0, 20.0), 2.5, 1.0 - t.progress(now), th.text.alpha(0.14), c);
                if !t.running() {
                    ui.p.icon(lead, "pause", 10.0, th.text2);
                }
                let v = b.take_right(64.0);
                ui.text(v, &f::countdown(t.left(now)), Font::BodyStrong, th.text, Al::Right);
                let n = timer_name(m, t.kind, &t.label);
                ui.text(b, &n, Font::Body, th.text2, Al::Left);
            } else {
                ui.p.icon(lead, "timer", 16.0, th.accent);
                let v = b.take_right(64.0);
                ui.text(v, &f::clock(sw.elapsed(now) / 1000), Font::BodyStrong, th.text, Al::Right);
                ui.text(b, ui.t("stopwatch"), Font::Body, th.text2, Al::Left);
            }
        }
        WidgetId::Transfers => {
            let Some((p, title, detail)) = work(m) else { return };
            match p {
                Some(p) => {
                    ui.p.ring(lead.center(20.0, 20.0), 2.5, p, th.text.alpha(0.14), th.accent);
                    ui.text(b.take_right(42.0), &f::percent(p, lang), Font::BodyStrong, th.text, Al::Right);
                }
                None => {
                    ui.p.icon(lead, "terminal", 15.0, th.accent);
                    ui.text(b.take_right(60.0), &detail, Font::BodyStrong, th.text, Al::Right);
                }
            }
            b.w -= 6.0;
            ui.text(b, &title, Font::Body, th.text2, Al::Left);
        }
        WidgetId::Battery => {
            let Some(p) = m.battery else { return };
            let low = !p.plugged && p.level * 100.0 <= m.s.low_battery as f32;
            ui.p.icon(lead, battery_icon(&p), 18.0, if low { th.error } else if p.plugged { th.success } else { th.text });
            ui.text(b.take_right(48.0), &f::percent(p.level, lang), Font::BodyStrong, th.text, Al::Right);
            ui.text(b, ui.t(if low { "battery.low" } else if p.charging { "battery.charging" } else if p.plugged { "battery.plugged" } else { "battery.on" }), Font::Body, th.text2, Al::Left);
        }
        WidgetId::Discord => {
            let Some((v, c)) = m.voice().and_then(|v| Some((v, v.channel.as_ref()?))) else { return };
            let (icon, col) = voice_icon(v, &th);
            let (name, n) = (c.name.clone(), c.people.len().to_string());
            ui.p.icon(lead, icon, 16.0, col);
            let t = b.take_right(38.0);
            ui.p.icon(r(t.x, t.y, 16.0, t.h), if v.sharing == Some(true) { "screen-share" } else { "messages-square" }, 13.0, th.text2);
            ui.text(r(t.x + 18.0, t.y, t.w - 18.0, t.h), &n, Font::Caption, th.text2, Al::Right);
            b.w -= 6.0;
            ui.text(b, &name, Font::BodyStrong, th.text, Al::Left);
            faces(ui, m, r(whole.x + 14.0, q.bottom() - 2.0, whole.w - 28.0, 28.0));
        }
        WidgetId::Shelf => {
            ui.p.icon(lead, "inbox", 16.0, th.accent);
            let t = ui.t("shelf.count").replace("{}", &m.shelf.items.len().to_string());
            ui.text(b, &t, Font::BodyStrong, th.text, Al::Left);
        }
        _ => {}
    }
}

// ----- the capsule standing at the left or right edge -----

/// One element of the standing capsule, top to bottom.
enum Bit {
    Icon(&'static str, Color),
    Strong(String),
    Small(String, Color),
    /// Progress, with an icon inside.
    Ring(f32, Color, Option<&'static str>),
    Art,
    Face(usize),
    Wave,
    Bar(f32),
    Mark,
}
const BIT_GAP: f32 = 4.0;

impl Bit {
    fn height(&self) -> f32 {
        match self {
            Self::Icon(..) | Self::Mark => 20.0,
            Self::Strong(_) => 16.0,
            Self::Small(..) => 14.0,
            Self::Ring(..) => 24.0,
            Self::Art | Self::Face(_) => 28.0,
            Self::Wave => 18.0,
            Self::Bar(_) => 58.0,
        }
    }
}

/// Activity behind the small button at the end.
fn upright_other(m: &Model, s: HubState) -> Option<WidgetId> {
    match s {
        HubState::Compact | HubState::Multiple => m.acts.secondary().first().map(|a| a.widget),
        _ => m.glance_tab().and(m.acts.primary()).map(|a| a.widget),
    }
}

fn upright_bits(m: &Model, s: HubState) -> Vec<Bit> {
    let (th, lang) = (m.th, m.lang);
    // Hours over minutes; a third line holds AM or PM.
    let clock = || {
        let (t, _) = win::local();
        f::time(t.h, t.min, m.h24).split([':', '.', ' ']).filter(|s| !s.is_empty()).map(|s| Bit::Strong(s.into())).collect::<Vec<_>>()
    };
    let dated = || {
        let d = win::local().0.date;
        let mut v = vec![Bit::Small(f::weekday_short(d.weekday(), lang).into(), th.text2), Bit::Strong(d.d.to_string())];
        v.push(Bit::Small(f::month(d.m, lang).chars().take(3).collect(), th.text2));
        v.extend(clock());
        v
    };
    let mut v = Vec::new();
    if matches!(s, HubState::Idle | HubState::DoNotDisturb) {
        if m.s.dnd {
            v.push(Bit::Icon("moon", th.accent));
        }
        match m.glance_tab() {
            Some(WidgetId::System) => {
                let s = m.sample.as_ref();
                let mem = s.map(|s| s.mem_used as f32 / s.mem_total.max(1) as f32);
                for (k, x) in [("sys.cpu.short", s.map(|s| s.cpu)), ("sys.mem.short", mem)] {
                    v.push(Bit::Small(m.t(k).into(), th.text2));
                    v.push(Bit::Strong(x.map_or("–".into(), |x| f::percent(x, lang))));
                }
            }
            Some(WidgetId::Media) => {
                v.push(Bit::Art);
                v.push(Bit::Icon(if m.media.now().is_some_and(|s| s.playing) { "play" } else { "pause" }, th.text2));
            }
            Some(WidgetId::Notifications) => v.extend([Bit::Icon("bell", th.accent), Bit::Strong(m.toasts.len().to_string())]),
            Some(WidgetId::Audio) => {
                let (icon, text) = glance_text(m, WidgetId::Audio);
                v.extend([Bit::Icon(icon, th.accent), Bit::Small(text, th.text)]);
            }
            Some(_) => v.extend(dated()),
            None => {
                match m.s.idle {
                    IdleContent::Icon if m.s.dnd => {}
                    IdleContent::Icon => v.push(Bit::Mark),
                    IdleContent::DateTime => v.extend(dated()),
                    _ => v.extend(clock()),
                }
                if m.audio.input.as_ref().is_some_and(|i| i.muted) && m.s.on(WidgetId::Audio) {
                    v.push(Bit::Icon("mic-off", th.error));
                }
            }
        }
        return v;
    }
    let Some(a) = m.acts.primary() else { return v };
    match a.widget {
        WidgetId::Media => {
            v.push(Bit::Art);
            let playing = m.media.now().is_some_and(|s| s.playing);
            v.push(if playing && m.s.visualizer { Bit::Wave } else { Bit::Icon(if playing { "play" } else { "pause" }, th.text2) });
        }
        WidgetId::Audio if a.key == "mic" => {
            let on = m.audio.input.as_ref().is_some_and(|i| !i.muted);
            v.push(if on { Bit::Icon("mic", th.success) } else { Bit::Icon("mic-off", th.error) });
        }
        WidgetId::Audio if a.key == "device" => v.push(Bit::Icon("headphones", th.accent)),
        WidgetId::Audio => {
            if let Some(o) = &m.audio.output {
                let s = if o.muted { m.t("muted").to_owned() } else { f::percent(o.volume, lang) };
                v.extend([Bit::Icon(volume_icon(o), th.text), Bit::Bar(if o.muted { 0.0 } else { o.volume }), Bit::Small(s, th.text2)]);
            }
        }
        WidgetId::Timers => {
            let now = win::unix();
            match m.timers.featured(now) {
                Some(t) => {
                    let c = if t.kind == Kind::Break { th.success } else { th.accent };
                    v.extend([Bit::Ring(1.0 - t.progress(now), c, (!t.running()).then_some("pause")), Bit::Small(f::countdown(t.left(now)), th.text)]);
                }
                None => v.extend([Bit::Icon("timer", th.accent), Bit::Small(f::clock(m.timers.stopwatch.elapsed(now) / 1000), th.text)]),
            }
        }
        WidgetId::Transfers => match work(m) {
            Some((Some(p), ..)) => v.extend([Bit::Ring(p, th.accent, None), Bit::Small(f::percent(p, lang), th.text)]),
            Some((None, _, detail)) => v.extend([Bit::Icon("terminal", th.accent), Bit::Small(detail, th.text)]),
            None => {}
        },
        WidgetId::Battery => {
            if let Some(p) = m.battery {
                let low = !p.plugged && p.level * 100.0 <= m.s.low_battery as f32;
                v.extend([Bit::Icon(battery_icon(&p), if low { th.error } else if p.plugged { th.success } else { th.text }), Bit::Small(f::percent(p.level, lang), th.text)]);
            }
        }
        WidgetId::Discord => {
            if let Some((x, c)) = m.voice().and_then(|x| Some((x, x.channel.as_ref()?))) {
                let (icon, col) = voice_icon(x, &th);
                v.extend([Bit::Icon(icon, col), Bit::Small(c.people.len().to_string(), th.text)]);
                let n = faces_shown(c.people.len(), 6);
                v.extend((0..n).map(Bit::Face));
                if n < c.people.len() {
                    v.push(Bit::Small(format!("+{}", c.people.len() - n), th.text2));
                }
            }
        }
        WidgetId::Shelf => v.extend([Bit::Icon("inbox", th.accent), Bit::Strong(m.shelf.items.len().to_string())]),
        _ => {}
    }
    v
}

fn upright(ui: &mut Ui, m: &mut Model, s: HubState, q: R) {
    let th = ui.th;
    let idle = matches!(s, HubState::Idle | HubState::DoNotDisturb);
    let bits = upright_bits(m, s);
    let other = upright_other(m, s);
    let mut b = q;
    if other.is_some() {
        b.h -= 34.0;
    }
    if idle {
        let name = match m.glance_tab() {
            Some(w) => glance_name(m, w),
            None if m.s.idle == IdleContent::Icon => ui.t("open_hub").to_owned(),
            None => idle_text(m),
        };
        ui.hit_all(id("idle", 0), q, &name, m.s.radius);
    } else {
        ui.hit_all(id("main", 0), b, ui.t("open_activity"), m.s.radius);
    }
    if let Some(o) = other {
        let c = r(q.x, q.bottom() - 38.0, q.w, 30.0).center(28.0, 28.0);
        ui.p.fill(c, 14.0, th.elevated);
        let verb = ui.t(if idle { "open_activity" } else { "switch_activity" });
        let name = format!("{verb}: {}", ui.t(&format!("widget.{}", o.descriptor().key)));
        if ui.icon_button_with(id("other", 0), c, o.descriptor().icon, &name, 13.0, th.text2, true) {
            if idle {
                m.go(Cmd::Open(o));
            } else {
                m.acts.cycle(win::now());
            }
        }
        if !idle && m.acts.secondary().len() > 1 {
            ui.p.fill(r(c.right() - 7.0, c.y + 1.0, 7.0, 7.0), 3.5, th.accent);
        }
    }
    let total = bits.iter().map(|b| b.height() + BIT_GAP).sum::<f32>() - BIT_GAP;
    let mut y = b.cy() - total / 2.0;
    for (n, bit) in bits.into_iter().enumerate() {
        let c = r(q.x + 2.0, y, q.w - 4.0, bit.height());
        y += bit.height() + BIT_GAP;
        match bit {
            Bit::Icon(i, col) => ui.p.icon(c, i, 16.0, col),
            // The idle capsule is named as a whole already.
            Bit::Strong(t) if idle => ui.p.text(c, &t, Font::BodyStrong, th.text, Al::Center),
            Bit::Small(t, col) if idle => ui.p.text(c, &t, Font::Caption, col, Al::Center),
            Bit::Strong(t) => ui.text(c, &t, Font::BodyStrong, th.text, Al::Center),
            Bit::Small(t, col) => ui.text(c, &t, Font::Caption, col, Al::Center),
            Bit::Ring(p, col, icon) => {
                let a = ui.anim(id("upring", n), 2, p, ui.motion.content());
                ui.p.ring(c.center(22.0, 22.0), 2.5, a, th.text.alpha(0.14), col);
                if let Some(i) = icon {
                    ui.p.icon(c, i, 10.0, th.text2);
                }
            }
            Bit::Art => {
                if let Some(s) = m.media.now() {
                    art(ui, s, c.center(28.0, 28.0), 7.0);
                }
            }
            Bit::Face(i) => {
                if let Some(p) = m.voice().and_then(|v| v.channel.as_ref()?.people.get(i).cloned()) {
                    face(ui, m, id("upface", i), &p, c.center(24.0, 24.0));
                }
            }
            Bit::Wave => {
                let col = media_color(ui, m);
                wave(ui, m, c.center(24.0, 16.0), col);
            }
            Bit::Bar(v) => ui.bar_up(id("osd", 1), c.center(5.0, c.h), v, th.accent, ui.t("volume")),
            Bit::Mark => {
                let a = c.center(14.0, 5.0);
                ui.p.fill(r(a.x, a.y - 2.5, a.w, a.h), 2.5, th.text2);
                ui.p.fill(r(c.cx() - 2.0, c.cy() + 1.8, 4.0, 4.0), 2.0, th.accent);
            }
        }
    }
}

fn expanded(ui: &mut Ui, m: &mut Model, q: R) {
    let Some(a) = m.acts.primary().cloned() else { return };
    let (th, lang) = (ui.th, m.lang);
    if ui.hit(id("expanded", 0), q, ui.t("open_panel"), 24.0) {
        m.go(Cmd::Open(a.widget));
    }
    let b = q.inset(16.0);
    let title = r(b.x, b.y, b.w, 20.0);
    match a.widget {
        WidgetId::Media => {
            let Some(s) = m.media.now().cloned() else { return };
            let mut top = r(b.x, b.y, b.w, 48.0);
            art(ui, &s, top.take_left(48.0), 10.0);
            top.take_left(12.0);
            let ctl = top.take_right(112.0);
            top.w -= 8.0;
            ui.text(r(top.x, top.y + 4.0, top.w, 20.0), &s.title, Font::Title, th.text, Al::Left);
            ui.caption(r(top.x, top.y + 25.0, top.w, 18.0), if s.artist.is_empty() { &s.app } else { &s.artist });
            transport(ui, m, &s, ctl.center(112.0, 34.0), 34.0);
            seek(ui, m, &s, r(b.x, b.y + 58.0, b.w, 28.0));
            player_row(ui, m, r(b.x, b.y + 94.0, b.w, 32.0));
        }
        WidgetId::Audio => {
            volume_row(ui, m, r(b.x, b.y + 2.0, b.w, 32.0), false);
            volume_row(ui, m, r(b.x, b.y + 40.0, b.w, 32.0), true);
        }
        WidgetId::Timers => {
            let now = win::unix();
            let Some(t) = m.timers.featured(now).cloned() else {
                let on = m.timers.stopwatch.running();
                ui.caption(title, ui.t("stopwatch"));
                ui.text(r(b.x, b.y + 24.0, 180.0, 40.0), &f::clock(m.timers.stopwatch.elapsed(now) / 1000), Font::Display, th.text, Al::Left);
                if ui.icon_toggle(id("sw", 0), r(b.right() - 40.0, b.y + 18.0, 40.0, 36.0), if on { "pause" } else { "play" }, ui.t(if on { "pause" } else { "start" }), on, true) {
                    m.timers.stopwatch.toggle(now);
                    m.go(Cmd::SaveTimers);
                }
                return;
            };
            let n = timer_name(m, t.kind, &t.label);
            ui.caption(title, &n);
            ui.text(r(b.x, b.y + 24.0, 180.0, 40.0), &f::countdown(t.left(now)), Font::Display, th.text, Al::Left);
            timer_buttons(ui, m, &t, r(b.right() - 132.0, b.y + 18.0, 132.0, 36.0));
        }
        WidgetId::Transfers => {
            let Some((p, name, detail)) = work(m) else { return };
            ui.text(title, &name, Font::BodyStrong, th.text, Al::Left);
            if let Some(p) = p {
                ui.bar(id("xfer", 0), r(b.x, b.y + 34.0, b.w, 5.0), p, th.accent, &name);
                ui.text(r(b.x, b.y + 50.0, b.w, 18.0), &f::percent(p, lang), Font::Caption, th.text2, Al::Left);
            }
            ui.text(r(b.x, b.y + 50.0, b.w, 18.0), &detail, Font::Caption, th.text2, Al::Right);
        }
        WidgetId::Battery => {
            let Some(p) = m.battery else { return };
            ui.p.icon(r(b.x, b.y + 14.0, 44.0, 44.0), battery_icon(&p), 34.0, if p.plugged { th.success } else { th.text });
            ui.text(r(b.x + 58.0, b.y + 10.0, 120.0, 30.0), &f::percent(p.level, lang), Font::Heading, th.text, Al::Left);
            let s = battery_detail(m, &p);
            ui.caption(r(b.x + 58.0, b.y + 40.0, b.w - 58.0, 18.0), &s);
        }
        WidgetId::Discord => {
            let Some(c) = m.voice().and_then(|v| v.channel.clone()) else { return };
            let n = ui.t("dc.people").replace("{}", &c.people.len().to_string());
            let mut t = title;
            let w = ui.p.g.measure(&n, Font::Caption) + 6.0;
            ui.text(t.take_right(w), &n, Font::Caption, th.text2, Al::Right);
            ui.text(t, &c.name, Font::BodyStrong, th.text, Al::Left);
            faces(ui, m, r(b.x + 2.0, b.y + 28.0, b.w - 4.0, 28.0));
            let down = faces_height(m);
            voice_row(ui, m, r(b.x, b.y + 32.0 + down, b.w, 38.0), false);
        }
        WidgetId::Shelf => {
            let t = ui.t("shelf.count").replace("{}", &m.shelf.items.len().to_string());
            ui.text(title, &t, Font::BodyStrong, th.text, Al::Left);
            let paths: Vec<String> = m.shelf.items.iter().take(7).map(|i| i.path.clone()).collect();
            for (n, p) in paths.iter().enumerate() {
                let c = r(b.x + n as f32 * 45.0, b.y + 30.0, 40.0, 40.0);
                match m.icon(p) {
                    Some(i) => ui.p.image(c.center(32.0, 32.0), &i, 0.0),
                    None => ui.p.icon(c, "file", 22.0, th.text2),
                }
            }
        }
        _ => {}
    }
}

fn battery_detail(m: &Model, p: &Battery) -> String {
    let mut s = m.t(if p.charging { "battery.charging" } else if p.plugged { "battery.plugged" } else { "battery.on" }).to_owned();
    if let Some(t) = p.secs_left.filter(|_| !p.plugged) {
        s += &format!("  ·  {}", m.t("battery.left").replace("{}", &f::duration(t as u64, m.lang)));
    }
    if p.saver {
        s += &format!("  ·  {}", m.t("battery.saver"));
    }
    s
}

fn notice(ui: &mut Ui, m: &mut Model, q: R) {
    let Some(n) = m.notices.front().cloned() else { return };
    let th = ui.th;
    let name = format!("{} {}", n.source, n.title);
    // A question is answered with its buttons, not by touching it anywhere.
    if !n.update && ui.hit(id("notice", 0), q, &name, 24.0) {
        m.notices.pop_front();
        if let Some(w) = n.open {
            m.go(Cmd::Open(w));
        }
    }
    let mut b = q.inset(12.0);
    let i = b.take_left(34.0);
    let i = r(i.x, i.y, 34.0, 34.0);
    match &n.image {
        Some(im) => ui.p.image(i.center(28.0, 28.0), im, 6.0),
        None => {
            ui.p.fill(i, 11.0, th.accent.alpha(if th.high_contrast { 0.0 } else { 0.16 }));
            ui.p.icon(i, n.icon, 17.0, th.accent);
        }
    }
    b.take_left(11.0);
    let x = b.take_right(28.0);
    if ui.icon_button_with(id("notice", 1), r(x.x, x.y, 28.0, 28.0), "x", ui.t("dismiss"), 13.0, th.text2, true) {
        m.notices.pop_front();
        if let Some(t) = n.toast {
            m.go(Cmd::ToastDismiss(t));
        }
        if n.update {
            m.go(Cmd::UpdateLater);
        }
    }
    b.w -= 6.0;
    ui.caption(r(b.x, b.y - 1.0, b.w, 16.0), &n.source);
    ui.text(r(b.x, b.y + 15.0, b.w, 19.0), &n.title, Font::BodyStrong, th.text, Al::Left);
    if !n.body.is_empty() {
        ui.text(r(b.x, b.y + 35.0, b.w, 18.0), &n.body.replace('\n', " "), Font::Body, th.text2, Al::Left);
    }
    if n.update {
        let mut c = r(q.x + 12.0, q.bottom() - 42.0, q.w - 24.0, 30.0);
        let w = (c.w - 8.0) / 2.0;
        if ui.button(id("notice", 2), c.take_left(w), ui.t("up.later"), false) {
            m.notices.pop_front();
            m.go(Cmd::UpdateLater);
        }
        if ui.button(id("notice", 3), c.take_right(w), ui.t("up.go"), true) {
            m.notices.pop_front();
            m.go(Cmd::UpdateInstall);
        }
    }
}

// ----- shared controls -----

fn transport(ui: &mut Ui, m: &mut Model, s: &Session, q: R, size: f32) {
    let w = q.w / 3.0;
    let c = |i: f32| r(q.x + i * w, q.y, w, q.h).center(size, size);
    let t = ui.th.text;
    if ui.icon_button_with(id("prev", 0), c(0.0), "skip-back", ui.t("media.prev"), 16.0, t, s.can_prev) {
        m.go(Cmd::Media(MediaCmd::Prev));
    }
    let (ic, n) = if s.playing { ("pause", "pause") } else { ("play", "play") };
    if ui.icon_button_with(id("play", 0), c(1.0), ic, ui.t(n), 20.0, t, s.can_play) {
        m.go(Cmd::Media(MediaCmd::Toggle));
    }
    if ui.icon_button_with(id("next", 0), c(2.0), "skip-forward", ui.t("media.next"), 16.0, t, s.can_next) {
        m.go(Cmd::Media(MediaCmd::Next));
    }
}

fn seek(ui: &mut Ui, m: &mut Model, s: &Session, mut q: R) {
    if s.len < 1.0 {
        // Live streams and some players report no timeline.
        ui.caption(q, &s.app);
        return;
    }
    let p = s.position(win::unix());
    let c = media_color(ui, m);
    let w = if s.len >= 3600.0 { 50.0 } else { 38.0 };
    let (a, z) = (q.take_left(w), q.take_right(w));
    ui.text(a, &f::clock(p as u64), Font::Caption, ui.th.text2, Al::Left);
    ui.text(z, &f::clock(s.len as u64), Font::Caption, ui.th.text2, Al::Right);
    let name = ui.t("media.seek");
    if s.can_seek {
        let text = f::clock(p as u64);
        if let Some(v) = ui.slider(id("seek", 0), q, p as f32, 0.0, s.len as f32, name, &text, c) {
            if let Some(cur) = m.media.sessions.get_mut(m.media.current) {
                cur.pos = v as f64;
                cur.at = win::unix();
            }
            m.go(Cmd::Media(MediaCmd::Seek(v as f64)));
        }
    } else {
        ui.bar(id("seek", 1), q.center(q.w - 8.0, 4.0), (p / s.len) as f32, c, name);
    }
}

fn volume_row(ui: &mut Ui, m: &mut Model, mut q: R, mic: bool) {
    let e = if mic { m.audio.input.clone() } else { m.audio.output.clone() };
    let icon = match &e {
        Some(e) if mic => if e.muted { "mic-off" } else { "mic" },
        Some(e) => volume_icon(e),
        None => if mic { "mic-off" } else { "volume-x" },
    };
    let (on, ok) = (e.as_ref().is_some_and(|e| e.muted), e.is_some());
    let name = ui.t(match (mic, on) { (false, false) => "mute", (false, true) => "unmute", (true, false) => "mic.mute", (true, true) => "mic.unmute" });
    if ui.icon_toggle(id("mute", mic as usize), q.take_left(36.0).center(36.0, 32.0), icon, name, on, ok) {
        m.go(Cmd::Audio(if mic { AudioCmd::MicMute(!on) } else { AudioCmd::Mute(!on) }));
    }
    q.take_left(6.0);
    let v = q.take_right(42.0);
    let Some(e) = e else {
        ui.caption(q, ui.t(if mic { "audio.nomic" } else { "audio.none" }));
        return;
    };
    let text = f::percent(e.volume, m.lang);
    ui.text(v, &text, Font::Caption, ui.th.text2, Al::Right);
    let c = if e.muted { ui.th.muted } else { ui.th.accent };
    if let Some(n) = ui.slider(id("vol", mic as usize), q, e.volume, 0.0, 1.0, ui.t(if mic { "mic.level" } else { "volume" }), &text, c) {
        let slot = if mic { &mut m.audio.input } else { &mut m.audio.output };
        if let Some(e) = slot {
            e.volume = n;
        }
        m.go(Cmd::Audio(if mic { AudioCmd::MicVolume(n) } else { AudioCmd::Volume(n) }));
        if on && n > 0.0 && !mic {
            m.go(Cmd::Audio(AudioCmd::Mute(false)));
        }
    }
}

/// Volume of the program that is playing, apart from the volume of the computer.
fn player_row(ui: &mut Ui, m: &mut Model, mut q: R) {
    let Some(e) = m.player_volume() else { return };
    let name = ui.t("media.volume").replace("{}", &e.name);
    let mute = format!("{} {}", ui.t(if e.muted { "unmute" } else { "mute" }), e.name);
    if ui.icon_toggle(id("plmute", 0), q.take_left(36.0).center(36.0, 32.0), volume_icon(&e), &mute, e.muted, true) {
        m.set_player(None, Some(!e.muted));
    }
    q.take_left(6.0);
    let text = f::percent(e.volume, m.lang);
    ui.text(q.take_right(42.0), &text, Font::Caption, ui.th.text2, Al::Right);
    let c = if e.muted { ui.th.muted } else { media_color(ui, m) };
    if let Some(n) = ui.slider(id("plvol", 0), q, e.volume, 0.0, 1.0, &name, &text, c) {
        m.set_player(Some(n), (e.muted && n > 0.0).then_some(false));
    }
}

fn voice_icon(v: &Voice, th: &hub_core::theme::Theme) -> (&'static str, Color) {
    if v.deaf {
        ("headphone-off", th.error)
    } else if v.mute {
        ("mic-off", th.error)
    } else {
        ("mic", th.success)
    }
}

/// The buttons of a voice channel. `panel`: the sounds are shown in place.
fn voice_row(ui: &mut Ui, m: &mut Model, q: R, panel: bool) {
    let Some(v) = m.voice().cloned() else { return };
    let inside = v.channel.is_some();
    let silent = v.mute || v.deaf;
    let sharing = v.sharing == Some(true);
    let sounds = panel && m.forms.sounds;
    let all = [
        (true, if silent { "mic-off" } else { "mic" }, if silent { "dc.unmute" } else { "dc.mute" }, silent, DiscordCmd::Mute(!silent)),
        (true, if v.deaf { "headphone-off" } else { "headphones" }, if v.deaf { "dc.undeafen" } else { "dc.deafen" }, v.deaf, DiscordCmd::Deafen(!v.deaf)),
        (v.sharing.is_some() && inside, if sharing { "screen-share-off" } else { "screen-share" }, if sharing { "dc.unshare" } else { "dc.share" }, sharing, DiscordCmd::Share),
        (inside, "phone-off", "dc.leave", false, DiscordCmd::Leave),
    ];
    let board = inside && !v.sounds.is_empty();
    let n = all.iter().filter(|b| b.0).count() + board as usize;
    let w = (q.w - 8.0 * (n - 1) as f32) / n as f32;
    let mut q = q;
    for (i, (_, icon, name, on, cmd)) in all.into_iter().enumerate().filter(|b| b.1.0) {
        if i == 3 && board {
            let c = q.take_left(w);
            q.take_left(8.0);
            ui.p.fill(c, 10.0, ui.th.surface2);
            if ui.icon_toggle(id("dcvoice", 9), c, "music", ui.t("dc.sounds"), sounds, true) {
                m.forms.sounds = !sounds;
                if !panel {
                    m.go(Cmd::Open(WidgetId::Discord));
                }
            }
        }
        let c = q.take_left(w);
        q.take_left(8.0);
        ui.p.fill(c, 10.0, ui.th.surface2);
        let hit = if i == 3 {
            ui.icon_button_with(id("dcvoice", i), c, icon, ui.t(name), 16.0, ui.th.error, true)
        } else {
            ui.icon_toggle(id("dcvoice", i), c, icon, ui.t(name), on, true)
        };
        if hit {
            m.go(Cmd::Discord(cmd));
        }
    }
}

fn discord(ui: &mut Ui, m: &mut Model, mut q: R) {
    let v = match m.discord.clone() {
        Link::On(v) => v,
        Link::Absent => return ui.empty(q, "messages-square", ui.t("dc.absent"), ui.t("dc.absent.d")),
        Link::Asking => return ui.empty(q, "messages-square", ui.t("dc.asking"), ui.t("dc.asking.d")),
        Link::Ready(why) if why != "dc.bad_id" => {
            let hint = ui.t(if why.is_empty() { "dc.ready.d" } else { why });
            if off(ui, m, q, "messages-square", ui.t("dc.ready"), hint, ui.t("dc.connect")) {
                m.go(Cmd::Discord(DiscordCmd::Connect));
            }
            return;
        }
        Link::Off | Link::Ready(_) => {
            if off(ui, m, q, "messages-square", ui.t("dc.setup"), ui.t("dc.setup.d"), ui.t("dc.setup.go")) {
                m.go(Cmd::Settings(Some(crate::settings::DISCORD_PAGE)));
            }
            return;
        }
    };
    let h = heading(ui, &mut q, v.channel.as_ref().map_or(ui.t("dc.nowhere"), |c| c.name.as_str()));
    if let Some(c) = &v.channel {
        let n = ui.t("dc.people").replace("{}", &c.people.len().to_string());
        ui.text(r(h.right() - 90.0, h.y - 2.0, 90.0, 22.0), &n, Font::Caption, ui.th.text2, Al::Right);
    }
    q.take_top(4.0);
    voice_row(ui, m, q.take_top(40.0), true);
    q.take_top(12.0);
    let Some(c) = v.channel else {
        ui.caption(q.take_top(18.0), ui.t("dc.nowhere.d"));
        return;
    };
    if m.forms.sounds && !v.sounds.is_empty() {
        let w = (q.w - 6.0) / 3.0;
        ui.scroll(id("dcsounds", 0), q, |ui, o| {
            for (i, s) in v.sounds.iter().enumerate() {
                let c = r(o.x + (i % 3) as f32 * w, o.y + (i / 3) as f32 * 38.0, w - 6.0, 32.0);
                if ui.visible(c) && ui.button(id("dcsound", i), c, &s.name, false) {
                    m.go(Cmd::Discord(DiscordCmd::Play(s.clone())));
                }
            }
            v.sounds.len().div_ceil(3) as f32 * 38.0
        });
        return;
    }
    ui.scroll(id("dcpeople", 0), q, |ui, o| {
        let th = ui.th;
        for (i, p) in c.people.iter().enumerate() {
            let mut c = r(o.x, o.y + i as f32 * 32.0, o.w - 6.0, 30.0);
            if !ui.visible(c) {
                continue;
            }
            let dot = c.take_left(30.0).center(24.0, 24.0);
            // The marks are at the end of the line here.
            face(ui, m, id("dcface", i), &Person { muted: false, ..p.clone() }, dot);
            c.take_left(6.0);
            if p.deaf {
                ui.p.icon(c.take_right(22.0), "headphone-off", 13.0, th.error);
            }
            if p.muted {
                ui.p.icon(c.take_right(22.0), "mic-off", 13.0, th.error);
            }
            ui.text(c, &p.name, Font::Body, if p.speaking { th.text } else { th.text2 }, Al::Left);
        }
        c.people.len() as f32 * 32.0
    });
}

fn heading(ui: &mut Ui, q: &mut R, s: &str) -> R {
    let h = q.take_top(26.0);
    ui.text(r(h.x, h.y - 2.0, h.w, 22.0), s, Font::Title, ui.th.text, Al::Left);
    h
}

// ----- panels -----

fn panel(ui: &mut Ui, m: &mut Model, w: WidgetId, q: R) {
    let mut b = q.inset(PAD);
    let mut bar = b.take_top(TABS_H);
    bar.h -= 6.0;
    let gear = bar.take_right(30.0);
    if ui.icon_button_with(id("gear", 0), gear.center(28.0, 28.0), "settings", ui.t("settings"), 15.0, ui.th.text2, true) {
        m.go(Cmd::Settings(None));
    }
    let tabs = m.tabs();
    let step = (bar.w / tabs.len().max(1) as f32).min(36.0);
    if let Some(i) = tabs.iter().position(|t| *t == w) {
        let x = ui.anim(id("tabpill", 0), 3, i as f32 * step, ui.motion.content());
        ui.p.fill(r(bar.x + x, bar.y, step.min(30.0), 28.0), 9.0, if ui.th.high_contrast { ui.th.accent } else { ui.th.elevated });
    }
    for (i, t) in tabs.iter().enumerate() {
        let d = t.descriptor();
        let c = r(bar.x + i as f32 * step, bar.y, step.min(30.0), 28.0);
        let on = *t == w;
        let n = ui.t(&format!("widget.{}", d.key));
        let hit = ui.hit_role(id("tab", i), c, n, 9.0, Role::Tab, on);
        ui.tip();
        if hit && !on {
            m.go(Cmd::Open(*t));
        }
        let col = if on && ui.th.high_contrast { ui.th.on_accent } else if on { ui.th.text } else { ui.th.muted };
        ui.p.icon(c, d.icon, 15.5, col);
    }
    b.take_top(4.0);
    match w {
        WidgetId::Quick => quick(ui, m, b),
        WidgetId::Media => media(ui, m, b),
        WidgetId::Audio => audio(ui, m, b),
        WidgetId::Timers => timers(ui, m, b),
        WidgetId::Clipboard => clipboard(ui, m, b),
        WidgetId::Shelf => shelf(ui, m, b),
        WidgetId::Transfers => transfers(ui, m, b),
        WidgetId::System => system(ui, m, b),
        WidgetId::Calendar => calendar(ui, m, b),
        WidgetId::Launcher => launcher(ui, m, b),
        WidgetId::Notifications => notifications(ui, m, b),
        WidgetId::Discord => discord(ui, m, b),
        WidgetId::Battery => {}
    }
}

fn quick(ui: &mut Ui, m: &mut Model, mut q: R) {
    volume_row(ui, m, q.take_top(32.0), false);
    q.take_top(6.0);
    volume_row(ui, m, q.take_top(32.0), true);
    q.take_top(6.0);
    let mut row = q.take_top(32.0);
    if let Some(b) = m.power.brightness {
        ui.p.icon(row.take_left(36.0), "sun", 16.0, ui.th.text);
        row.take_left(6.0);
        let v = row.take_right(42.0);
        let t = f::percent(b as f32 / 100.0, m.lang);
        ui.text(v, &t, Font::Caption, ui.th.text2, Al::Right);
        if let Some(n) = ui.slider(id("bright", 0), row, b as f32, 0.0, 100.0, ui.t("brightness"), &t, ui.th.accent) {
            m.power.brightness = Some(n as u8);
            m.go(Cmd::Brightness(n as u8));
        }
    } else {
        ui.p.icon(row.take_left(36.0), "sun", 16.0, ui.th.muted);
        row.take_left(14.0);
        ui.caption(row, ui.t("brightness.none"));
    }
    q.take_top(10.0);
    let mut row = q.take_top(34.0);
    let w = (row.w - 8.0) / 2.0;
    let dnd = m.s.dnd;
    let c = row.take_left(w);
    if tile(ui, id("dnd", 0), c, if dnd { "moon" } else { "bell" }, ui.t("dnd"), dnd) {
        m.s.dnd = !dnd;
        m.go(Cmd::Apply);
    }
    row.take_left(8.0);
    let plan = m.power.active.and_then(|a| m.power.schemes.iter().position(|s| s.0 == a));
    match plan {
        Some(i) if m.power.schemes.len() > 1 => {
            let n = m.power.schemes[i].1.clone();
            if tile(ui, id("plan", 0), row, "gauge", &n, false) {
                m.go(Cmd::Scheme(m.power.schemes[(i + 1) % m.power.schemes.len()].0));
            }
        }
        _ => {
            if tile(ui, id("plan", 1), row, "gauge", ui.t("power.settings"), false) {
                m.go(Cmd::Launch("ms-settings:powersleep".into(), String::new(), false, ui.t("power.settings").into()));
            }
        }
    }
    q.take_top(10.0);
    // User shortcuts, then the Windows settings tile.
    let n = m.s.shortcuts.len();
    let cell = q.w / 5.0;
    ui.scroll(id("links", 0), q, |ui, o| {
        for i in 0..=n {
            let c = r(o.x + (i % 5) as f32 * cell, o.y + (i / 5) as f32 * 60.0, cell - 4.0, 58.0);
            let s = m.s.shortcuts.get(i).cloned();
            let name = s.as_ref().map_or(ui.t("windows.settings").to_owned(), |s| s.name.clone());
            let hit = ui.hit(id("link", i), c, &name, 10.0);
            let ic = r(c.x, c.y + 7.0, c.w, 26.0);
            match s.as_ref().and_then(|s| m.icon(&s.target)) {
                Some(i) => ui.p.image(ic.center(24.0, 24.0), &i, 0.0),
                None => ui.p.icon(ic, if s.is_some() { "app-window" } else { "wrench" }, 18.0, ui.th.text2),
            }
            ui.p.text(r(c.x + 3.0, c.y + 36.0, c.w - 6.0, 16.0), &name, Font::Caption, ui.th.text2, Al::Center);
            if hit {
                let s = s.unwrap_or(hub_core::config::Shortcut { name, target: "ms-settings:".into(), args: String::new(), track: false });
                m.go(Cmd::Launch(s.target, s.args, s.track, s.name));
                m.go(Cmd::Close);
            }
        }
        (n / 5 + 1) as f32 * 60.0
    });
}

fn tile(ui: &mut Ui, i: Id, q: R, icon: &'static str, label: &str, on: bool) -> bool {
    let a = ui.anim(i, 2, on as u8 as f32, ui.motion.content());
    ui.p.fill(q, 10.0, ui.th.surface2.mix(ui.th.accent, a));
    if ui.th.high_contrast {
        ui.p.stroke(q, 10.0, 1.0, ui.th.border);
    }
    let hit = ui.hit_role(i, q, label, 10.0, Role::Toggle, on);
    let c = ui.th.text.mix(ui.th.on_accent, a);
    let mut b = q;
    ui.p.icon(b.take_left(36.0), icon, 15.0, c);
    b.w -= 8.0;
    ui.p.text(b, label, Font::Body, c, Al::Left);
    hit
}

fn media(ui: &mut Ui, m: &mut Model, mut q: R) {
    let Some(s) = m.media.now().cloned() else {
        ui.empty(q, "music", ui.t("media.none"), ui.t("media.none.hint"));
        return;
    };
    let mut top = q.take_top(96.0);
    art(ui, &s, top.take_left(96.0), 14.0);
    top.take_left(16.0);
    ui.text(r(top.x, top.y + 6.0, top.w, 24.0), &s.title, Font::Title, ui.th.text, Al::Left);
    ui.text(r(top.x, top.y + 30.0, top.w, 20.0), &s.artist, Font::Body, ui.th.text2, Al::Left);
    ui.text(r(top.x, top.y + 68.0, top.w - 60.0, 18.0), &s.app, Font::Caption, ui.th.muted, Al::Left);
    if s.playing && m.s.visualizer {
        let c = media_color(ui, m);
        wave(ui, m, r(top.right() - 40.0, top.y + 62.0, 38.0, 26.0), c);
    }
    q.take_top(8.0);
    let line = q.take_top(28.0);
    // The app name is already shown above, so nothing stands in for a missing timeline.
    if s.len >= 1.0 {
        seek(ui, m, &s, line);
    }
    transport(ui, m, &s, q.take_top(40.0).center(180.0, 40.0), 40.0);
    if m.player_volume().is_some() {
        q.take_top(6.0);
        player_row(ui, m, q.take_top(34.0));
    }
    if m.media.sessions.len() > 1 {
        q.take_top(8.0);
        let list: Vec<_> = m.media.sessions.iter().map(|s| (s.id.clone(), s.app.clone())).collect();
        let w = ((q.w + 6.0) / list.len().min(4) as f32) - 6.0;
        for (i, (sid, app)) in list.iter().take(4).enumerate() {
            let c = r(q.x + i as f32 * (w + 6.0), q.y, w, 30.0);
            let on = i == m.media.current;
            ui.p.fill(c, 8.0, if on { ui.th.elevated } else { ui.th.surface2 });
            let hit = ui.hit_role(id("sess", i), c, app, 8.0, Role::Tab, on);
            ui.tip();
            if hit {
                m.go(Cmd::Media(MediaCmd::Select(sid.clone())));
            }
            ui.p.text(c.inset(6.0), app, Font::Caption, if on { ui.th.text } else { ui.th.text2 }, Al::Center);
        }
    }
}

fn audio(ui: &mut Ui, m: &mut Model, mut q: R) {
    for mic in [false, true] {
        let mut h = q.take_top(18.0);
        let link = h.take_right(110.0);
        let n = if mic { m.audio.input.as_ref() } else { m.audio.output.as_ref() }.map(|e| e.name.clone()).unwrap_or_default();
        ui.caption(h, &n);
        let (count, page, label) = if mic {
            (m.audio.inputs.len(), "ms-settings:sound", "audio.change_in")
        } else {
            (m.audio.outputs.len(), "ms-settings:sound", "audio.change")
        };
        if count > 1 {
            let hit = ui.hit(id("dev", mic as usize), link, ui.t(label), 6.0);
            ui.p.text(link, ui.t("change"), Font::Caption, ui.th.accent, Al::Right);
            if hit {
                m.go(Cmd::Launch(page.into(), String::new(), false, ui.t(label).into()));
            }
        }
        q.take_top(4.0);
        volume_row(ui, m, q.take_top(32.0), mic);
        q.take_top(12.0);
    }
    ui.p.fill(q.take_top(1.0), 0.0, ui.th.border);
    q.take_top(10.0);
    let apps = m.audio.apps.clone();
    if apps.is_empty() {
        ui.caption(q.take_top(24.0), ui.t("audio.noapps"));
        return;
    }
    ui.scroll(id("apps", 0), q, |ui, o| {
        for (i, a) in apps.iter().enumerate() {
            let mut c = r(o.x, o.y + i as f32 * 40.0, o.w - 6.0, 36.0);
            let name = if a.name.is_empty() { ui.t("audio.system").to_owned() } else { a.name.clone() };
            if ui.icon_button_with(id("appmute", i), c.take_left(32.0).center(30.0, 30.0), if a.muted { "volume-x" } else { "volume-2" },
                &format!("{} {name}", ui.t(if a.muted { "unmute" } else { "mute" })), 14.0, if a.muted { ui.th.error } else { ui.th.text2 }, true) {
                m.go(Cmd::Audio(AudioCmd::AppMute(a.key.clone(), !a.muted)));
            }
            c.take_left(4.0);
            ui.label(c.take_left(132.0), &name);
            c.take_left(8.0);
            let v = c.take_right(42.0);
            let t = f::percent(a.volume, m.lang);
            ui.text(v, &t, Font::Caption, ui.th.text2, Al::Right);
            if let Some(n) = ui.slider(id("appvol", i), c, a.volume, 0.0, 1.0, &name, &t, if a.muted { ui.th.muted } else { ui.th.accent }) {
                m.audio.apps[i].volume = n;
                m.go(Cmd::Audio(AudioCmd::AppVolume(a.key.clone(), n)));
            }
        }
        apps.len() as f32 * 40.0
    });
}

fn timer_buttons(ui: &mut Ui, m: &mut Model, t: &hub_core::timers::Timer, q: R) {
    let now = win::unix();
    let i = t.id as usize;
    let c = |n: f32| r(q.right() - 40.0 - n * 44.0, q.y, 40.0, q.h);
    if ui.icon_button(id("tdel", i), c(0.0), "x", ui.t("delete")) {
        m.timers.remove(t.id);
        m.go(Cmd::SaveTimers);
    }
    if ui.icon_button(id("treset", i), c(1.0), "rotate-ccw", ui.t("reset")) {
        m.timers.reset(t.id, now);
        m.go(Cmd::SaveTimers);
    }
    let on = t.running();
    if ui.icon_button(id("tpause", i), c(2.0), if on { "pause" } else { "play" }, ui.t(if on { "pause" } else { "resume" })) {
        m.timers.toggle(t.id, now);
        m.go(Cmd::SaveTimers);
    }
}

fn timers(ui: &mut Ui, m: &mut Model, mut q: R) {
    let now = win::unix();
    let mut row = q.take_top(32.0);
    let go = row.take_right(72.0);
    row.w -= 8.0;
    let mins = row.take_left(96.0);
    row.take_left(8.0);
    let mut start = ui.edit(id("tmin", 0), mins, &mut m.forms.timer, ui.t("timer.length"), 8);
    start |= ui.edit(id("tlabel", 0), row, &mut m.forms.timer_label, ui.t("timer.label"), 60);
    let ms = f::parse_duration(&m.forms.timer);
    if (ui.button_with(id("tgo", 0), go, None, ui.t("start"), true, ms.is_some()) || start) && ms.is_some() {
        let label = std::mem::take(&mut m.forms.timer_label);
        m.timers.start(Kind::Countdown, ms.unwrap_or(0), label.trim(), now);
        m.forms.timer.clear();
        m.go(Cmd::SaveTimers);
    }
    q.take_top(8.0);
    let mut row = q.take_top(30.0);
    let w = (row.w - 5.0 * 6.0) / 6.0;
    for (i, n) in [1u32, 5, 10, 15].into_iter().enumerate() {
        let c = row.take_left(w);
        row.take_left(6.0);
        if ui.button(id("preset", i), c, &f::duration(n as u64 * 60, m.lang), false) {
            m.timers.start(Kind::Countdown, n as u64 * 60_000, "", now);
            m.go(Cmd::SaveTimers);
        }
    }
    if ui.button_with(id("focus", 0), row, Some("brain"), ui.t("timer.focus"), false, true) {
        m.timers.start(Kind::Focus, m.s.focus_minutes as u64 * 60_000, "", now);
        m.go(Cmd::SaveTimers);
    }
    q.take_top(12.0);
    // Stopwatch
    let mut sw = q.take_top(44.0);
    ui.p.fill(sw, 10.0, ui.th.surface2);
    sw = sw.inset(6.0);
    let on = m.timers.stopwatch.running();
    let el = m.timers.stopwatch.elapsed(now);
    ui.p.icon(sw.take_left(30.0), "clock", 15.0, ui.th.text2);
    ui.text(sw.take_left(110.0), &f::clock(el / 1000), Font::Title, ui.th.text, Al::Left);
    if ui.icon_button_with(id("swreset", 0), sw.take_right(34.0), "rotate-ccw", ui.t("reset"), 15.0, ui.th.text, el > 0) {
        m.timers.stopwatch.reset();
        m.go(Cmd::SaveTimers);
    }
    if ui.icon_button_with(id("swlap", 0), sw.take_right(34.0), "flag", ui.t("lap"), 15.0, ui.th.text, on) {
        m.timers.stopwatch.lap(now);
        m.go(Cmd::SaveTimers);
    }
    if ui.icon_button(id("swgo", 0), sw.take_right(34.0), if on { "pause" } else { "play" }, ui.t(if on { "pause" } else { "start" })) {
        m.timers.stopwatch.toggle(now);
        m.go(Cmd::SaveTimers);
    }
    if let Some(l) = m.timers.stopwatch.laps.last() {
        let t = format!("{} {}  {}", ui.t("lap"), m.timers.stopwatch.laps.len(), f::clock(l / 1000));
        ui.text(sw, &t, Font::Caption, ui.th.text2, Al::Center);
    }
    q.take_top(8.0);
    let list = m.timers.list.clone();
    if list.is_empty() {
        ui.empty(q, "timer", ui.t("timer.none"), ui.t("timer.none.hint"));
        return;
    }
    ui.scroll(id("tlist", 0), q, |ui, o| {
        for (i, t) in list.iter().enumerate() {
            let mut c = r(o.x, o.y + i as f32 * 50.0, o.w - 4.0, 46.0);
            timer_buttons(ui, m, t, r(c.right() - 132.0, c.y + 6.0, 132.0, 34.0));
            let ring = c.take_left(40.0).center(30.0, 30.0);
            let col = if t.kind == Kind::Break { ui.th.success } else { ui.th.accent };
            ui.p.ring(ring, 3.0, 1.0 - t.progress(now), ui.th.text.alpha(0.14), col);
            ui.p.icon(ring, match t.kind { Kind::Countdown => "timer", Kind::Focus => "brain", Kind::Break => "coffee" }, 12.0, ui.th.text2);
            c.take_left(6.0);
            c.w -= 136.0;
            ui.text(r(c.x, c.y + 5.0, c.w, 20.0), &f::countdown(t.left(now)), Font::Title, ui.th.text, Al::Left);
            let n = timer_name(m, t.kind, &t.label);
            ui.caption(r(c.x, c.y + 24.0, c.w, 16.0), &n);
        }
        list.len() as f32 * 50.0
    });
}

fn off(ui: &mut Ui, m: &mut Model, q: R, icon: &'static str, title: &str, hint: &str, button: &str) -> bool {
    ui.empty(r(q.x, q.y, q.w, q.h - 60.0), icon, title, hint);
    let _ = m;
    let w = ui.button_width(button, false);
    ui.button(id("enable", 0), r(q.cx() - w / 2.0, q.bottom() - 56.0, w, 32.0), button, true)
}

fn clipboard(ui: &mut Ui, m: &mut Model, mut q: R) {
    let mut row = q.take_top(32.0);
    let clear = row.take_right(32.0);
    row.w -= 4.0;
    let private = row.take_right(32.0);
    row.w -= 8.0;
    ui.edit(id("cs", 0), row, &mut m.forms.clip, ui.t("search"), 80);
    let p = m.s.private_mode;
    if ui.icon_toggle(id("private", 0), private, if p { "eye-off" } else { "eye" }, ui.t("clip.private"), p, true) {
        m.s.private_mode = !p;
        m.go(Cmd::Apply);
    }
    let any = !m.clips.items.is_empty();
    let confirming = m.forms.confirm == Some("clip");
    if ui.icon_button_with(id("cclear", confirming as usize), clear, if confirming { "check" } else { "trash-2" },
        ui.t(if confirming { "clip.clear.sure" } else { "clip.clear" }), 15.0, if confirming { ui.th.error } else { ui.th.text2 }, any) {
        if confirming {
            m.go(Cmd::ClipClear);
            m.forms.confirm = None;
        } else {
            m.forms.confirm = Some("clip");
        }
    }
    q.take_top(8.0);
    if p {
        let mut b = q.take_top(26.0);
        ui.p.icon(b.take_left(22.0), "eye-off", 13.0, ui.th.warning);
        ui.caption(b, ui.t("clip.private.on"));
    }
    // Searching reads every text completely: once per change, not in every frame.
    if m.found.as_ref().is_none_or(|(q, rev, _)| *q != m.forms.clip || *rev != m.clips.rev()) {
        m.found = Some((m.forms.clip.clone(), m.clips.rev(), m.clips.search(&m.forms.clip).iter().map(|e| e.id).collect()));
    }
    let list = m.found.as_ref().map(|f| f.2.clone()).unwrap_or_default();
    if list.is_empty() {
        let searching = !m.forms.clip.trim().is_empty();
        ui.empty(q, "clipboard-list", ui.t(if searching { "nothing" } else { "clip.none" }), ui.t(if searching { "nothing.hint" } else { "clip.none.hint" }));
        return;
    }
    ui.scroll(id("clist", 0), q, |ui, o| {
        const H: f32 = 48.0;
        for (i, e) in list.iter().enumerate() {
            let c = r(o.x, o.y + i as f32 * H, o.w - 6.0, H - 4.0);
            if !ui.visible(c) {
                continue;
            }
            let Some(e) = m.clips.items.iter().find(|x| x.id == *e).cloned() else { continue };
            let n = e.id as usize;
            let text = e.content.preview();
            if ui.hit(id("clip", n), c, &text, 9.0) {
                m.go(Cmd::ClipCopy(e.id));
            }
            let mut b = c.inset(6.0);
            let lead = b.take_left(32.0);
            match &e.content {
                Content::Image { .. } => match m.thumbs.get(&e.id).cloned().flatten() {
                    Some(t) => ui.p.image(lead.center(32.0, 32.0), &t, 6.0),
                    None => ui.p.icon(lead, "image", 16.0, ui.th.text2),
                },
                Content::Files(_) => ui.p.icon(lead, "folder", 16.0, ui.th.text2),
                Content::Text(_) => ui.p.icon(lead, "file-text", 16.0, ui.th.text2),
            }
            b.take_left(8.0);
            if ui.icon_button_with(id("cdel", n), b.take_right(28.0), "x", ui.t("delete"), 13.0, ui.th.muted, true) {
                m.go(Cmd::ClipDelete(e.id));
            }
            if ui.icon_button_with(id("cpin", n), b.take_right(28.0), if e.pinned { "pin-off" } else { "pin" }, ui.t(if e.pinned { "unpin" } else { "pin" }), 13.0,
                if e.pinned { ui.th.accent } else { ui.th.muted }, true) {
                m.clips.toggle_pin(e.id);
                m.go(Cmd::SaveClips);
            }
            b.w -= 6.0;
            ui.p.text(r(b.x, b.y, b.w, 18.0), &text, Font::Body, ui.th.text, Al::Left);
            let ago = f::duration(win::unix().saturating_sub(e.at) / 1000, m.lang);
            let sub = match &e.app { Some(a) => format!("{ago}  ·  {}", a.trim_end_matches(".exe")), None => ago };
            ui.p.text(r(b.x, b.y + 17.0, b.w, 16.0), &sub, Font::Caption, ui.th.muted, Al::Left);
        }
        list.len() as f32 * H
    });
}

fn shelf(ui: &mut Ui, m: &mut Model, mut q: R) {
    if m.shelf.items.is_empty() {
        if off(ui, m, q, "inbox", ui.t("shelf.none"), ui.t("shelf.none.hint"), ui.t("shelf.add")) {
            m.go(Cmd::ShelfAdd);
        }
        return;
    }
    let mut foot = r(q.x, q.bottom() - 32.0, q.w, 32.0);
    q.h -= 40.0;
    let n = ui.t("shelf.count").replace("{}", &m.shelf.items.len().to_string());
    let mut h = heading(ui, &mut q, &n);
    if ui.icon_button_with(id("sclear", 0), h.take_right(28.0).center(28.0, 26.0), "trash-2", ui.t("shelf.clear"), 14.0, ui.th.text2, true) {
        m.shelf.clear();
        m.go(Cmd::SaveShelf);
    }
    if ui.icon_button_with(id("scopy", 0), h.take_right(28.0).center(28.0, 26.0), "copy", ui.t("shelf.paths"), 14.0, ui.th.text2, true) {
        m.go(Cmd::ShelfCopyPaths);
    }
    if ui.icon_button_with(id("sadd", 0), h.take_right(28.0).center(28.0, 26.0), "plus", ui.t("shelf.add"), 15.0, ui.th.text2, true) {
        m.go(Cmd::ShelfAdd);
    }
    let some = !m.shelf.present().is_empty();
    let w = (foot.w - 16.0) / 3.0;
    let all = foot.take_left(w);
    ui.button_with(id("sdrag", 0), all, Some("grip-vertical"), ui.t("shelf.drag"), false, some);
    if ui.st.dragged == Some(id("sdrag", 0)) && !ui.inert {
        m.go(Cmd::ShelfDrag(m.shelf.present()));
    }
    foot.take_left(8.0);
    if ui.button_with(id("scp", 0), foot.take_left(w), Some("copy"), ui.t("shelf.copyto"), false, some) {
        m.go(Cmd::ShelfTransfer(Op::Copy));
    }
    foot.take_left(8.0);
    if ui.button_with(id("smv", 0), foot, Some("folder-input"), ui.t("shelf.moveto"), false, some) {
        m.go(Cmd::ShelfTransfer(Op::Move));
    }
    let items = m.shelf.items.clone();
    ui.scroll(id("slist", 0), q, |ui, o| {
        const H: f32 = 48.0;
        for (i, it) in items.iter().enumerate() {
            let c = r(o.x, o.y + i as f32 * H, o.w - 6.0, H - 4.0);
            if !ui.visible(c) {
                continue;
            }
            let name = hub_core::shelf::file_name(&it.path);
            let me = id("sitem", i);
            let ok = it.info != Info::Missing;
            if ui.hit(me, c, &name, 9.0) && ok {
                m.go(Cmd::ShelfOpen(it.path.clone()));
            }
            if ui.st.dragged == Some(me) && !ui.inert && ok {
                m.go(Cmd::ShelfDrag(vec![it.path.clone()]));
            }
            let mut b = c.inset(6.0);
            let lead = b.take_left(32.0);
            match m.icon(&it.path).filter(|_| ok) {
                Some(i) => ui.p.image(lead.center(28.0, 28.0), &i, 0.0),
                None => ui.p.icon(lead, if ok { "file" } else { "triangle-alert" }, 18.0, if ok { ui.th.text2 } else { ui.th.warning }),
            }
            b.take_left(8.0);
            if ui.icon_button_with(id("sdel", i), b.take_right(28.0), "x", ui.t("shelf.remove"), 13.0, ui.th.muted, true) {
                m.shelf.remove(&it.path);
                m.go(Cmd::SaveShelf);
            }
            if ui.icon_button_with(id("sshow", i), b.take_right(28.0), "folder-open", ui.t("shelf.reveal"), 13.0, ui.th.muted, ok) {
                m.go(Cmd::ShelfReveal(it.path.clone()));
            }
            b.w -= 6.0;
            ui.p.text(r(b.x, b.y, b.w, 18.0), &name, Font::Body, if ok { ui.th.text } else { ui.th.text2 }, Al::Left);
            let s = match it.info {
                Info::File(n) => f::bytes(n, m.lang),
                Info::Folder => ui.t("folder").into(),
                Info::Missing => ui.t("shelf.missing").into(),
            };
            ui.text(r(b.x, b.y + 17.0, b.w, 16.0), &s, Font::Caption, ui.th.muted, Al::Left);
        }
        items.len() as f32 * H
    });
}

fn transfers(ui: &mut Ui, m: &mut Model, mut q: R) {
    let mut row = q.take_top(32.0);
    let go = row.take_right(98.0);
    row.w -= 8.0;
    let enter = ui.edit(id("url", 0), row, &mut m.forms.url, ui.t("dl.url"), 2000);
    let ok = crate::jobs::download_name(m.forms.url.trim()).is_some();
    if (ui.button_with(id("urlgo", 0), go, Some("download"), ui.t("dl.go"), true, ok) || enter) && ok {
        let u = std::mem::take(&mut m.forms.url);
        m.forms.error = None;
        m.go(Cmd::Download(DlCmd::Add(u.trim().into())));
    }
    if let Some(("dl", e)) = m.forms.error.clone() {
        ui.text(q.take_top(22.0), &e, Font::Caption, ui.th.error, Al::Left);
    }
    q.take_top(10.0);
    if work_empty(m) {
        ui.empty(q, "arrow-down-up", ui.t("tr.none"), ui.t("tr.none.hint"));
        return;
    }
    ui.scroll(id("trlist", 0), q, |ui, o| {
        let mut y = o.y;
        let w = o.w - 6.0;
        let mut cmds = Vec::new();
        for t in &m.transfers {
            let i = t.job.id as usize;
            let c = r(o.x, y, w, 62.0);
            ui.p.fill(c, 10.0, ui.th.surface2);
            let mut b = c.inset(10.0);
            let dest = hub_core::shelf::file_name(&t.job.dest.to_string_lossy());
            let verb = ui.t(if t.job.op == Op::Copy { "tr.copy" } else { "tr.move" }).replace("{}", &dest);
            match &t.state {
                JobState::Planning => {
                    ui.label(r(b.x, b.y, b.w, 18.0), &verb);
                    ui.caption(r(b.x, b.y + 22.0, b.w, 18.0), ui.t("tr.planning"));
                }
                JobState::Asking(p) => {
                    let s = ui.t("tr.exists").replace("{}", &p.collisions.len().to_string());
                    ui.text(r(b.x, b.y - 3.0, b.w - 24.0, 18.0), &s, Font::Caption, ui.th.warning, Al::Left);
                    if ui.icon_button_with(id("trx", i), r(b.right() - 20.0, b.y - 5.0, 22.0, 20.0), "x", ui.t("cancel"), 12.0, ui.th.text2, true) {
                        cmds.push(Cmd::JobRemove(t.job.id));
                    }
                    let bw = (b.w - 12.0) / 3.0;
                    for (n, (k, p)) in [("tr.keep", Collision::KeepBoth), ("tr.skip", Collision::Skip), ("tr.over", Collision::Overwrite)].into_iter().enumerate() {
                        if ui.button(id("trask", i * 4 + n), r(b.x + n as f32 * (bw + 6.0), b.y + 18.0, bw, 26.0), ui.t(k), false) {
                            cmds.push(Cmd::JobRun(t.job.id, p));
                        }
                    }
                }
                JobState::Running(p, rate) => {
                    if ui.icon_button_with(id("trc", i), b.take_right(28.0).center(28.0, 28.0), "x", ui.t("cancel"), 14.0, ui.th.text2, true) {
                        cmds.push(Cmd::JobCancel(t.job.id));
                    }
                    b.w -= 6.0;
                    ui.label(r(b.x, b.y - 3.0, b.w, 18.0), if p.files == 1 { &p.current } else { &verb });
                    ui.bar(id("trb", i), r(b.x, b.y + 20.0, b.w, 4.0), p.done as f32 / p.total.max(1) as f32, ui.th.accent, &verb);
                    let mut s = format!("{} / {}  ·  {}", f::bytes(p.done, m.lang), f::bytes(p.total, m.lang), f::rate(rate.bytes_per_sec, m.lang));
                    if let Some(e) = rate.eta_secs(p.total - p.done) {
                        s += &format!("  ·  {}", f::duration(e, m.lang));
                    }
                    ui.caption(r(b.x, b.y + 28.0, b.w, 16.0), &s);
                }
                JobState::Interrupted => {
                    if ui.button(id("trr", i), b.take_right(84.0).center(84.0, 28.0), ui.t("resume"), true) {
                        cmds.push(Cmd::JobResume(t.job.id));
                    }
                    b.w -= 4.0;
                    if ui.icon_button_with(id("trd", i), b.take_right(28.0).center(28.0, 28.0), "x", ui.t("tr.forget"), 13.0, ui.th.text2, true) {
                        cmds.push(Cmd::JobRemove(t.job.id));
                    }
                    ui.label(r(b.x, b.y, b.w, 18.0), &verb);
                    ui.text(r(b.x, b.y + 22.0, b.w, 18.0), ui.t("tr.interrupted"), Font::Caption, ui.th.warning, Al::Left);
                }
                JobState::Done(o) => {
                    if ui.icon_button_with(id("trd", i), b.take_right(28.0).center(28.0, 28.0), "x", ui.t("dismiss"), 13.0, ui.th.text2, true) {
                        cmds.push(Cmd::JobRemove(t.job.id));
                    }
                    b.w -= 6.0;
                    ui.label(r(b.x, b.y, b.w, 18.0), &verb);
                    let (s, c) = if o.cancelled {
                        (ui.t("tr.cancelled").to_owned(), ui.th.text2)
                    } else if let Some(e) = o.errors.first() {
                        (format!("{}: {e}", ui.t("tr.errors").replace("{}", &o.errors.len().to_string())), ui.th.error)
                    } else {
                        (ui.t("tr.done").replace("{}", &o.copied.to_string()).replace("{s}", &o.skipped.to_string()), ui.th.success)
                    };
                    ui.text(r(b.x, b.y + 22.0, b.w, 18.0), &s, Font::Caption, c, Al::Left);
                }
            }
            y += 68.0;
        }
        for (i, d) in m.downloads.iter().enumerate() {
            let c = r(o.x, y, w, 62.0);
            ui.p.fill(c, 10.0, ui.th.surface2);
            let mut b = c.inset(10.0);
            let done = d.state == DlState::Done;
            if ui.icon_button_with(id("dlx", i), b.take_right(28.0).center(28.0, 28.0), "x", ui.t(if done { "dismiss" } else { "cancel" }), 14.0, ui.th.text2, true) {
                cmds.push(Cmd::Download(DlCmd::Cancel(d.id.clone())));
            }
            let mid = b.take_right(28.0).center(28.0, 28.0);
            match d.state {
                DlState::Done => {
                    if ui.icon_button_with(id("dlshow", i), mid, "folder-open", ui.t("shelf.reveal"), 14.0, ui.th.text2, true) {
                        cmds.push(Cmd::ShelfReveal(d.path.to_string_lossy().into_owned()));
                    }
                }
                DlState::Paused | DlState::Failed => {
                    if ui.icon_button_with(id("dlgo", i), mid, "play", ui.t("resume"), 14.0, ui.th.text2, true) {
                        cmds.push(Cmd::Download(DlCmd::Resume(d.id.clone())));
                    }
                }
                _ => {
                    if ui.icon_button_with(id("dlstop", i), mid, "pause", ui.t("pause"), 14.0, ui.th.text2, true) {
                        cmds.push(Cmd::Download(DlCmd::Pause(d.id.clone())));
                    }
                }
            }
            b.w -= 6.0;
            ui.label(r(b.x, b.y - 3.0, b.w, 18.0), &d.name);
            let of = d.total.map_or(String::new(), |t| format!(" / {}", f::bytes(t, m.lang)));
            let size = format!("{}{of}", f::bytes(d.done, m.lang));
            let (s, c) = match d.state {
                DlState::Active => (format!("{size}  ·  {}", f::rate(d.rate, m.lang)), ui.th.text2),
                DlState::Waiting => (ui.t("dl.wait").to_owned(), ui.th.text2),
                DlState::Paused => (format!("{}  ·  {size}", ui.t("paused")), ui.th.text2),
                DlState::Failed => (if d.error.is_empty() { ui.t("dl.failed").to_owned() } else { d.error.clone() }, ui.th.error),
                DlState::Done => (format!("{}  ·  {}", ui.t("dl.done"), f::bytes(d.done, m.lang)), ui.th.success),
            };
            if let Some(t) = d.total.filter(|_| !done) {
                ui.bar(id("dlb", i), r(b.x, b.y + 20.0, b.w, 4.0), d.done as f32 / t.max(1) as f32, ui.th.accent, &d.name);
            }
            ui.text(r(b.x, b.y + if done { 20.0 } else { 28.0 }, b.w, 16.0), &s, Font::Caption, c, Al::Left);
            y += 68.0;
        }
        for t in &m.tasks {
            let c = r(o.x, y, w, 40.0);
            ui.p.fill(c, 10.0, ui.th.surface2);
            let mut b = c.inset(10.0);
            ui.p.icon(b.take_left(20.0), "terminal", 14.0, ui.th.accent);
            b.take_left(6.0);
            ui.text(b, &f::clock(win::unix().saturating_sub(t.started) / 1000), Font::Caption, ui.th.text2, Al::Right);
            b.w -= 60.0;
            ui.label(b, &t.name);
            y += 46.0;
        }
        m.cmds.extend(cmds);
        y - o.y
    });
}

fn system(ui: &mut Ui, m: &mut Model, mut q: R) {
    let Some(s) = m.sample.clone() else {
        ui.empty(q, "activity", ui.t("sys.wait"), "");
        return;
    };
    let l = m.lang;
    let mut row = q.take_top(96.0);
    let gpu = s.gpu.is_some();
    let n = if gpu { 3.0 } else { 2.0 };
    let w = (row.w - (n - 1.0) * 8.0) / n;
    let mem = s.mem_used as f32 / s.mem_total.max(1) as f32;
    let rings = [("sys.cpu", Some(s.cpu), String::new()), ("sys.mem", Some(mem), format!("{} / {}", f::bytes(s.mem_used, l), f::bytes(s.mem_total, l))), ("sys.gpu", s.gpu, String::new())];
    for (i, (k, v, sub)) in rings.into_iter().enumerate() {
        let Some(v) = v else { continue };
        let c = row.take_left(w);
        row.take_left(8.0);
        ui.p.fill(c, 12.0, ui.th.surface2);
        let a = ui.anim(id("ring", i), 2, v, ui.motion.content());
        let ring = r(c.x + 10.0, c.y + 14.0, 44.0, 44.0);
        let col = if v > 0.9 { ui.th.warning } else { ui.th.accent };
        ui.p.ring(ring, 4.0, a, ui.th.text.alpha(0.12), col);
        let name = ui.t(k);
        ui.text(r(ring.right() + 8.0, c.y + 14.0, c.right() - ring.right() - 12.0, 22.0), &f::percent(v, l), Font::Title, ui.th.text, Al::Left);
        ui.caption(r(ring.right() + 8.0, c.y + 36.0, c.right() - ring.right() - 12.0, 18.0), name);
        ui.text(r(c.x + 10.0, c.bottom() - 26.0, c.w - 20.0, 18.0), &sub, Font::Caption, ui.th.muted, Al::Left);
    }
    q.take_top(8.0);
    // Processor history from real samples only.
    let g = q.take_top(48.0);
    ui.p.fill(g, 10.0, ui.th.surface2);
    let i = g.inset(8.0);
    let h = &m.cpu_hist;
    let step = i.w / 59.0;
    for (n, (a, b)) in h.iter().zip(h.iter().skip(1)).enumerate() {
        let x = i.right() - (h.len() - 1 - n) as f32 * step;
        ui.p.line(x, i.bottom() - a * i.h, x + step, i.bottom() - b * i.h, 1.5, ui.th.accent);
    }
    q.take_top(10.0);
    let mut lines = vec![
        ("arrow-down", ui.t("sys.down"), f::rate(s.down, l)),
        ("arrow-up", ui.t("sys.up"), f::rate(s.up, l)),
        ("clock", ui.t("sys.uptime"), f::duration(s.uptime, l)),
    ];
    if let Some(d) = s.disk {
        lines.insert(2, ("hard-drive", ui.t("sys.disk"), f::rate(d, l)));
    }
    if let Some(b) = m.battery {
        lines.push((battery_icon(&b), ui.t("widget.battery"), f::percent(b.level, l)));
    }
    let w = (q.w - 16.0) / 2.0;
    for (i, (ic, k, v)) in lines.into_iter().enumerate() {
        let mut c = r(q.x + (i % 2) as f32 * (w + 16.0), q.y + (i / 2) as f32 * 28.0, w, 24.0);
        ui.p.icon(c.take_left(20.0), ic, 13.0, ui.th.muted);
        c.take_left(4.0);
        ui.caption(c, k);
        ui.text(c, &v, Font::Caption, ui.th.text, Al::Right);
    }
}

fn calendar(ui: &mut Ui, m: &mut Model, mut q: R) {
    let (now, _) = win::local();
    let today = now.date;
    let l = m.lang;
    let month = today.add_months(m.forms.month);
    let mut h = q.take_top(28.0);
    if ui.icon_button_with(id("mnext", 0), h.take_right(28.0), "chevron-right", ui.t("cal.next"), 15.0, ui.th.text2, true) {
        m.forms.month += 1;
    }
    if ui.icon_button_with(id("mprev", 0), h.take_right(28.0), "chevron-left", ui.t("cal.prev"), 15.0, ui.th.text2, true) {
        m.forms.month -= 1;
    }
    if m.forms.month != 0 || m.forms.day.is_some_and(|d| d != today) {
        let t = ui.t("today_title");
        let w = ui.button_width(t, false);
        if ui.button(id("mtoday", 0), h.take_right(w).center(w - 6.0, 24.0), t, false) {
            m.forms.month = 0;
            m.forms.day = None;
        }
    }
    let t = if m.forms.month == 0 { f::date_long(today, l) } else { format!("{} {}", f::month(month.m, l), month.y) };
    ui.text(h, &t, Font::Title, ui.th.text, Al::Left);
    q.take_top(4.0);
    let cw = q.w / 7.0;
    let head = q.take_top(18.0);
    for i in 0..7 {
        ui.p.text(r(head.x + i as f32 * cw, head.y, cw, 18.0), f::weekday_short(i, l), Font::Caption, ui.th.muted, Al::Center);
    }
    let first = month.add_days(-(month.weekday() as i64));
    let sel: Date = m.forms.day.unwrap_or(today);
    for i in 0..42 {
        let d = first.add_days(i);
        let c = r(q.x + (i % 7) as f32 * cw, q.y + (i / 7) as f32 * 27.0, cw, 27.0).center(30.0, 26.0);
        let inside = d.m == month.m;
        if d == today {
            ui.p.fill(c, 9.0, ui.th.accent);
        } else if d == sel {
            ui.p.fill(c, 9.0, ui.th.elevated);
        }
        let name = f::date_long(d, l);
        if ui.hit_role(id("day", i as usize), c, &name, 9.0, Role::Button, d == sel) {
            m.forms.day = Some(d);
        }
        let col = if d == today { ui.th.on_accent } else if inside { ui.th.text } else { ui.th.muted.fade(0.7) };
        ui.p.text(c, &d.d.to_string(), Font::Body, col, Al::Center);
        if m.reminders.on_day(d).next().is_some() {
            ui.p.fill(r(c.cx() - 2.0, c.bottom() - 5.0, 4.0, 3.0), 1.5, if d == today { ui.th.on_accent } else { ui.th.accent });
        }
    }
    q.take_top(6.0 * 27.0 + 8.0);
    let mut row = q.take_top(32.0);
    let add = row.take_right(32.0);
    row.w -= 6.0;
    let time = row.take_right(76.0);
    row.w -= 6.0;
    let hint = format!("{} · {}", ui.t("cal.add"), f::date_short(sel, l));
    let mut go = ui.edit(id("rt", 0), row, &mut m.forms.remind, &hint, 100);
    go |= ui.edit(id("rtime", 0), time, &mut m.forms.remind_time, "09:00", 5);
    let at = if m.forms.remind_time.trim().is_empty() { Some((9, 0)) } else { f::parse_time(&m.forms.remind_time) };
    let ok = at.is_some() && !m.forms.remind.trim().is_empty();
    if (ui.icon_button_with(id("radd", 0), add, "plus", ui.t("cal.add"), 16.0, ui.th.accent, ok) || go) && ok {
        let (h, min) = at.unwrap_or_default();
        if m.reminders.add(&m.forms.remind, DateTime { date: sel, h, min }) {
            m.forms.remind.clear();
            m.forms.remind_time.clear();
            m.go(Cmd::SaveReminders);
        }
    }
    q.take_top(6.0);
    let list: Vec<_> = if m.forms.day.is_some() {
        m.reminders.on_day(sel).cloned().collect()
    } else {
        m.reminders.upcoming(now.minutes()).take(20).cloned().collect()
    };
    if list.is_empty() {
        ui.text(r(q.x, q.y + 8.0, q.w, 20.0), ui.t("cal.none"), Font::Caption, ui.th.muted, Al::Center);
        return;
    }
    ui.scroll(id("rlist", 0), q, |ui, o| {
        for (i, e) in list.iter().enumerate() {
            let mut c = r(o.x, o.y + i as f32 * 30.0, o.w - 6.0, 28.0);
            if ui.icon_button_with(id("rdel", e.id as usize), c.take_right(28.0), "x", ui.t("delete"), 12.0, ui.th.muted, true) {
                m.reminders.remove(e.id);
                m.go(Cmd::SaveReminders);
            }
            let w = c.take_right(110.0);
            ui.text(w, &f::when(DateTime::from_minutes(e.at), today, m.h24, l), Font::Caption, ui.th.text2, Al::Right);
            c.w -= 8.0;
            ui.label(c, &e.title);
        }
        list.len() as f32 * 30.0
    });
}

fn launcher(ui: &mut Ui, m: &mut Model, mut q: R) {
    let field = id("ls", 0);
    let enter = ui.edit(field, q.take_top(32.0), &mut m.forms.app, ui.t("app.search"), 60);
    q.take_top(8.0);
    let Some(apps) = m.apps.as_ref() else {
        ui.empty(q, "layout-grid", ui.t("app.wait"), "");
        m.go(Cmd::WantApps);
        return;
    };
    let query = hub_core::clipboard::fold(m.forms.app.trim());
    let list: Vec<AppEntry> = if query.is_empty() {
        // Favourites in the user's order, then everything else.
        let fav: Vec<_> = m.s.favorites.iter().filter_map(|f| apps.iter().find(|a| a.id == *f)).cloned().collect();
        fav.into_iter().chain(apps.iter().filter(|a| !m.s.favorites.contains(&a.id)).cloned()).collect()
    } else {
        let mut v: Vec<_> = apps
            .iter()
            .filter_map(|a| {
                let n = hub_core::clipboard::fold(&a.name);
                let rank = if n.starts_with(&query) { 0 } else if n.split(' ').any(|w| w.starts_with(&query)) { 1 } else if n.contains(&query) { 2 } else { return None };
                Some((rank, a.clone()))
            })
            .collect();
        v.sort_by_key(|x| x.0);
        v.into_iter().map(|x| x.1).collect()
    };
    if list.is_empty() {
        ui.empty(q, "search", ui.t("nothing"), ui.t("nothing.hint"));
        return;
    }
    if enter {
        m.go(Cmd::LaunchApp(list[0].id.clone()));
        m.go(Cmd::Close);
    }
    ui.scroll(id("alist", 0), q, |ui, o| {
        const H: f32 = 40.0;
        for (i, a) in list.iter().enumerate() {
            let c = r(o.x, o.y + i as f32 * H, o.w - 6.0, H - 2.0);
            if !ui.visible(c) {
                continue;
            }
            if ui.hit(id("app", i), c, &a.name, 9.0) {
                m.go(Cmd::LaunchApp(a.id.clone()));
                m.go(Cmd::Close);
            }
            let mut b = c.inset(5.0);
            let lead = b.take_left(30.0);
            match m.icon(&format!("{}{}", crate::shell::APP_PREFIX, a.id)) {
                Some(i) => ui.p.image(lead.center(24.0, 24.0), &i, 0.0),
                None => ui.p.icon(lead, "app-window", 16.0, ui.th.muted),
            }
            b.take_left(8.0);
            let at = m.s.favorites.iter().position(|f| *f == a.id);
            let star = b.take_right(28.0);
            if ui.icon_button_with(id("fav", i), star, "star", ui.t(if at.is_some() { "app.unfav" } else { "app.fav" }), 14.0, if at.is_some() { ui.th.warning } else { ui.th.muted.fade(0.7) }, true) {
                match at {
                    Some(n) => {
                        m.s.favorites.remove(n);
                    }
                    None => m.s.favorites.push(a.id.clone()),
                }
                m.go(Cmd::Apply);
            }
            if let Some(n) = at.filter(|n| *n > 0 && query.is_empty()) {
                if ui.icon_button_with(id("favup", i), b.take_right(28.0), "chevron-up", ui.t("move_up"), 14.0, ui.th.muted, true) {
                    m.s.favorites.swap(n, n - 1);
                    m.go(Cmd::Apply);
                }
            }
            ui.p.text(b, &a.name, Font::Body, ui.th.text, Al::Left);
        }
        list.len() as f32 * H
    });
}

fn notifications(ui: &mut Ui, m: &mut Model, mut q: R) {
    match m.access {
        Access::Allowed => {}
        Access::Unavailable => {
            ui.empty(q, "bell-off", ui.t("nt.unavailable"), ui.t("nt.unavailable.hint"));
            return;
        }
        Access::Denied => {
            if off(ui, m, q, "bell-off", ui.t("nt.denied"), ui.t("nt.denied.hint"), ui.t("nt.open")) {
                m.go(Cmd::Launch("ms-settings:privacy-notifications".into(), String::new(), false, ui.t("nt.open").into()));
            }
            return;
        }
        Access::Unknown => {
            if off(ui, m, q, "bell", ui.t("nt.ask"), ui.t("nt.ask.hint"), ui.t("nt.allow")) {
                m.go(Cmd::ToastAccess);
            }
            return;
        }
    }
    let list: Vec<Toast> = m.toasts.iter().filter(|t| !m.s.notify_blocked.contains(&t.app)).cloned().collect();
    if list.is_empty() {
        ui.empty(q, "bell", ui.t("nt.none"), ui.t("nt.none.hint"));
        return;
    }
    let mut h = heading(ui, &mut q, ui.t("widget.notifications"));
    if ui.icon_button_with(id("ntclear", 0), h.take_right(28.0).center(28.0, 26.0), "trash-2", ui.t("nt.clear"), 14.0, ui.th.text2, true) {
        m.go(Cmd::ToastClear);
    }
    // Grouped by application, newest group first.
    let mut groups: Vec<(String, Vec<Toast>)> = Vec::new();
    for t in list {
        match groups.iter_mut().find(|g| g.0 == t.app) {
            Some(g) => g.1.push(t),
            None => groups.push((t.app.clone(), vec![t])),
        }
    }
    ui.scroll(id("ntlist", 0), q, |ui, o| {
        let mut y = o.y;
        for (gi, (app, items)) in groups.iter().enumerate() {
            let mut c = r(o.x, y, o.w - 6.0, 26.0);
            let lead = c.take_left(22.0);
            match &items[0].icon {
                Some(i) => ui.p.image(lead.center(16.0, 16.0), i, 3.0),
                None => ui.p.icon(lead, "bell", 13.0, ui.th.muted),
            }
            let s = if items.len() > 1 { format!("{app}  ·  {}", items.len()) } else { app.clone() };
            if ui.icon_button_with(id("ntblock", gi), c.take_right(26.0), "bell-off", &ui.t("nt.block").replace("{}", app), 12.0, ui.th.muted, true) {
                m.s.notify_blocked.push(app.clone());
                m.go(Cmd::Apply);
            }
            let prio = m.s.notify_priority.contains(app);
            if ui.icon_button_with(id("ntprio", gi), c.take_right(26.0), "star", ui.t(if prio { "nt.unprio" } else { "nt.prio" }), 12.0, if prio { ui.th.warning } else { ui.th.muted }, true) {
                if prio {
                    m.s.notify_priority.retain(|a| a != app);
                } else {
                    m.s.notify_priority.push(app.clone());
                }
                m.go(Cmd::Apply);
            }
            ui.caption(c, &s);
            y += 28.0;
            for t in items {
                let body = if m.s.hide_sensitive { ui.t("nt.hidden").to_owned() } else { t.body.replace('\n', " ") };
                let hh = if body.is_empty() { 32.0 } else { 48.0 };
                let c = r(o.x, y, o.w - 6.0, hh);
                ui.p.fill(c, 9.0, ui.th.surface2);
                let mut b = c.inset(8.0);
                let x = b.take_right(24.0);
                if ui.icon_button_with(id("ntx", t.id as usize), r(x.x, x.y - 3.0, 24.0, 22.0), "x", ui.t("dismiss"), 12.0, ui.th.muted, true) {
                    m.go(Cmd::ToastDismiss(t.id));
                }
                let title = if m.s.hide_sensitive { ui.t("nt.new").to_owned() } else { t.title.clone() };
                ui.text(r(b.x, b.y - 2.0, b.w, 18.0), &title, Font::BodyStrong, ui.th.text, Al::Left);
                ui.caption(r(b.x, b.y + 16.0, b.w, 16.0), &body);
                y += hh + 5.0;
            }
            y += 4.0;
        }
        y - o.y
    });
}

/// Which clock drives redraws: `None` when nothing on screen changes by itself.
pub fn tick(m: &Model, s: HubState) -> Option<u64> {
    let now = win::unix();
    let second = |target: u64| Some(target.max(20));
    let shown = match s {
        HubState::Compact | HubState::Multiple | HubState::Expanded => m.acts.primary().map(|a| a.widget),
        HubState::Panel(w) => Some(w),
        _ => None,
    };
    match shown {
        Some(WidgetId::Timers) => {
            let t = m.timers.list.iter().filter(|t| t.running()).map(|t| t.left(now) % 1000 + 1).min();
            let w = m.timers.stopwatch.running().then(|| 1000 - m.timers.stopwatch.elapsed(now) % 1000);
            [t, w].into_iter().flatten().min().and_then(second)
        }
        Some(WidgetId::Media) if !matches!(s, HubState::Compact | HubState::Multiple) => {
            let p = m.media.now().filter(|p| p.playing && p.len > 0.0)?;
            second(1000 - (p.position(now) * 1000.0) as u64 % 1000)
        }
        Some(WidgetId::Transfers) if !m.tasks.is_empty() => second(1000 - now % 1000),
        _ => None,
    }
}
