//! The voice controls of a running Discord client, spoken over the local interface it
//! documents for other programs (RPC). This half knows the messages and their meaning;
//! it neither opens the connection nor signs in.
use serde_json::{json, Value};

/// Documented permissions: voice settings, who is in the channel, and notifications.
pub const SCOPES: [&str; 4] = ["rpc", "rpc.voice.read", "rpc.voice.write", "rpc.notifications.read"];
/// Only for the screen sharing button. Discord does not document them, so the rest has to
/// work without them.
pub const SHARE_SCOPES: [&str; 2] = ["rpc.screenshare.read", "rpc.screenshare.write"];
/// Has to be entered as a redirect on the application's page. Nothing listens there.
pub const REDIRECT: &str = "http://127.0.0.1";
pub const HANDSHAKE: u32 = 0;
pub const FRAME: u32 = 1;
pub const CLOSE: u32 = 2;
pub const PING: u32 = 3;
pub const PONG: u32 = 4;
/// Larger messages are not from Discord.
pub const MAX_FRAME: usize = 8 << 20;
const MAX_PEOPLE: usize = 100;
const MAX_SOUNDS: usize = 300;

pub fn frame(op: u32, body: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(8 + body.len());
    v.extend(op.to_le_bytes());
    v.extend((body.len() as u32).to_le_bytes());
    v.extend(body);
    v
}
/// Kind and length of the message that follows.
pub fn header(b: [u8; 8]) -> Option<(u32, usize)> {
    let n = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    (n(4) as usize <= MAX_FRAME).then_some((n(0), n(4) as usize))
}

/// An application id is a number of 17 to 20 digits.
pub fn valid_id(s: &str) -> bool {
    (17..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn base64url(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..=c.len() {
            s.push(A[(n >> (18 - 6 * i)) as usize & 63] as char);
        }
    }
    s
}

pub fn form(fields: &[(&str, &str)]) -> String {
    let esc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    fields.iter().map(|(k, v)| format!("{}={}", esc(k), esc(v))).collect::<Vec<_>>().join("&")
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Person {
    pub id: String,
    pub name: String,
    /// Where Discord keeps the picture: `user/version`. Empty without one.
    pub avatar: String,
    pub muted: bool,
    pub deaf: bool,
    pub speaking: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub people: Vec<Person>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    pub id: String,
    pub guild: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Voice {
    pub mute: bool,
    pub deaf: bool,
    pub channel: Option<Channel>,
    /// `None` when Discord did not grant control over screen sharing.
    pub sharing: Option<bool>,
    pub sounds: Vec<Clip>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub title: String,
    pub body: String,
}

#[derive(Default)]
pub struct Got {
    pub send: Vec<Value>,
    pub changed: bool,
    pub message: Option<Message>,
}

#[derive(Default)]
pub struct Client {
    pub voice: Voice,
    nonce: u64,
    /// Channel whose changes are being reported.
    following: Option<String>,
    /// Who is speaking changes several times a second: only asked for while it is on screen.
    watching: bool,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(100).collect()
}
fn yes(v: &Value) -> bool {
    v.as_bool().unwrap_or(false)
}

/// The two become part of an address, so nothing but the expected characters passes.
fn avatar(id: &str, hash: &Value) -> String {
    let h = hash.as_str().unwrap_or_default();
    let ok = (1..=64).contains(&h.len()) && h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') && !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    if ok { format!("{id}/{h}") } else { String::new() }
}

fn person(v: &Value) -> Option<Person> {
    let (u, s) = (&v["user"], &v["voice_state"]);
    let id = text(&u["id"]);
    let name = [&v["nick"], &u["global_name"], &u["username"]].into_iter().map(text).find(|n| !n.trim().is_empty())?;
    let avatar = avatar(&id, &u["avatar"]);
    let deaf = yes(&s["self_deaf"]) || yes(&s["deaf"]);
    Some(Person { muted: deaf || yes(&s["self_mute"]) || yes(&s["mute"]) || yes(&s["suppress"]), deaf, speaking: false, id, name, avatar }).filter(|p| !p.id.is_empty())
}

impl Client {
    pub fn ask(&mut self, cmd: &str, args: Value) -> Value {
        self.nonce += 1;
        json!({ "cmd": cmd, "args": args, "nonce": self.nonce.to_string() })
    }
    fn listen(&mut self, on: bool, evt: &str, args: Value) -> Value {
        let mut v = self.ask(if on { "SUBSCRIBE" } else { "UNSUBSCRIBE" }, args);
        v["evt"] = evt.into();
        v
    }

    /// Signed in: asks for the current state and for changes.
    pub fn begin(&mut self, auth: &Value, messages: bool) -> Vec<Value> {
        let has = |s: &str| auth["scopes"].as_array().is_some_and(|a| a.iter().any(|x| x == s));
        self.voice = Voice { sharing: has("rpc.screenshare.write").then_some(false), ..Default::default() };
        self.following = None;
        let mut v = vec![self.listen(true, "VOICE_SETTINGS_UPDATE", json!({})), self.listen(true, "VOICE_CHANNEL_SELECT", json!({}))];
        if has("rpc.screenshare.read") {
            v.push(self.listen(true, "SCREENSHARE_STATE_UPDATE", json!({})));
        }
        if messages {
            v.push(self.listen(true, "NOTIFICATION_CREATE", json!({})));
        }
        for c in ["GET_VOICE_SETTINGS", "GET_SELECTED_VOICE_CHANNEL", "GET_SOUNDBOARD_SOUNDS"] {
            v.push(self.ask(c, json!({})));
        }
        v
    }

    pub fn messages(&mut self, on: bool) -> Value {
        self.listen(on, "NOTIFICATION_CREATE", json!({}))
    }

    fn speaking(&mut self, on: bool, id: &str) -> Vec<Value> {
        ["SPEAKING_START", "SPEAKING_STOP"].map(|e| self.listen(on, e, json!({ "channel_id": id }))).into()
    }

    /// The channel is on screen, or no longer.
    pub fn watch(&mut self, on: bool) -> Vec<Value> {
        if std::mem::replace(&mut self.watching, on) == on {
            return vec![];
        }
        for p in self.voice.channel.iter_mut().flat_map(|c| &mut c.people) {
            p.speaking = false;
        }
        self.following.clone().map(|id| self.speaking(on, &id)).unwrap_or_default()
    }

    fn follow(&mut self, to: Option<String>) -> Vec<Value> {
        if self.following == to {
            return vec![];
        }
        let mut v = Vec::new();
        for (on, id) in [(false, std::mem::replace(&mut self.following, to.clone())), (true, to)] {
            let Some(id) = id else { continue };
            for e in ["VOICE_STATE_CREATE", "VOICE_STATE_UPDATE", "VOICE_STATE_DELETE"] {
                v.push(self.listen(on, e, json!({ "channel_id": id })));
            }
            if self.watching {
                v.extend(self.speaking(on, &id));
            }
        }
        v
    }

    pub fn mute(&mut self, on: bool) -> Value {
        // Speaking while deafened is impossible, so unmuting ends both, as in Discord itself.
        let a = if on || !self.voice.deaf { json!({ "mute": on }) } else { json!({ "mute": false, "deaf": false }) };
        self.ask("SET_VOICE_SETTINGS", a)
    }
    pub fn deafen(&mut self, on: bool) -> Value {
        self.ask("SET_VOICE_SETTINGS", json!({ "deaf": on }))
    }
    pub fn leave(&mut self) -> Value {
        self.ask("SELECT_VOICE_CHANNEL", json!({ "channel_id": null }))
    }
    /// Without a program Discord lets the user choose what to share.
    pub fn share(&mut self, pid: Option<u32>) -> Value {
        self.ask("TOGGLE_SCREENSHARE", pid.map_or(json!({}), |p| json!({ "pid": p })))
    }
    pub fn play(&mut self, c: &Clip) -> Value {
        let mut a = json!({ "sound_id": c.id });
        if !c.guild.is_empty() && c.guild != "0" {
            a["guild_id"] = c.guild.as_str().into();
        }
        self.ask("PLAY_SOUNDBOARD_SOUND", a)
    }

    pub fn receive(&mut self, v: &Value) -> Got {
        let mut g = Got::default();
        let (cmd, evt, d) = (v["cmd"].as_str().unwrap_or_default(), v["evt"].as_str().unwrap_or_default(), &v["data"]);
        if evt == "ERROR" {
            return g;
        }
        let before = self.voice.clone();
        match (cmd, evt) {
            ("GET_VOICE_SETTINGS" | "SET_VOICE_SETTINGS", _) | ("DISPATCH", "VOICE_SETTINGS_UPDATE") => {
                if let Some(b) = d["mute"].as_bool() {
                    self.voice.mute = b;
                }
                if let Some(b) = d["deaf"].as_bool() {
                    self.voice.deaf = b;
                }
            }
            ("DISPATCH", "VOICE_CHANNEL_SELECT") => {
                if d["channel_id"].is_string() {
                    g.send.push(self.ask("GET_SELECTED_VOICE_CHANNEL", json!({})));
                } else {
                    self.voice.channel = None;
                    self.voice.sharing = self.voice.sharing.map(|_| false);
                    g.send = self.follow(None);
                }
            }
            ("GET_SELECTED_VOICE_CHANNEL", _) => {
                let id = text(&d["id"]);
                self.voice.channel = (!id.is_empty()).then(|| {
                    let mut people: Vec<Person> = d["voice_states"].as_array().into_iter().flatten().filter_map(person).take(MAX_PEOPLE).collect();
                    people.sort_by_key(|p| p.name.to_lowercase());
                    Channel { id: id.clone(), name: text(&d["name"]), people }
                });
                g.send = self.follow((!id.is_empty()).then_some(id));
            }
            ("DISPATCH", "VOICE_STATE_CREATE" | "VOICE_STATE_UPDATE") => {
                if let (Some(c), Some(mut p)) = (&mut self.voice.channel, person(d)) {
                    if let Some(old) = c.people.iter().position(|x| x.id == p.id) {
                        p.speaking = c.people.remove(old).speaking && !p.muted;
                    }
                    if c.people.len() < MAX_PEOPLE {
                        let key = p.name.to_lowercase();
                        let at = c.people.partition_point(|x| x.name.to_lowercase() <= key);
                        c.people.insert(at, p);
                    }
                }
            }
            ("DISPATCH", "VOICE_STATE_DELETE") => {
                if let Some(c) = &mut self.voice.channel {
                    c.people.retain(|p| Some(p.id.as_str()) != d["user"]["id"].as_str());
                }
            }
            ("DISPATCH", "SPEAKING_START" | "SPEAKING_STOP") if self.watching => {
                for p in self.voice.channel.iter_mut().flat_map(|c| &mut c.people) {
                    if Some(p.id.as_str()) == d["user_id"].as_str() {
                        p.speaking = evt == "SPEAKING_START";
                    }
                }
            }
            ("DISPATCH", "SCREENSHARE_STATE_UPDATE") => self.voice.sharing = self.voice.sharing.map(|_| yes(&d["active"])),
            ("GET_SOUNDBOARD_SOUNDS", _) => {
                // Described by the community, not by Discord: accept both plausible shapes.
                let list = d.as_array().or_else(|| d["soundboard_sounds"].as_array());
                self.voice.sounds = list
                    .into_iter()
                    .flatten()
                    .filter(|s| s["available"].as_bool() != Some(false))
                    .map(|s| Clip { id: text(&s["sound_id"]), guild: text(&s["guild_id"]), name: text(&s["name"]) })
                    .filter(|s| !s.id.is_empty() && !s.name.is_empty())
                    .take(MAX_SOUNDS)
                    .collect();
            }
            ("DISPATCH", "NOTIFICATION_CREATE") => {
                let long = |v: &Value| v.as_str().unwrap_or_default().chars().take(300).collect::<String>();
                let m = Message { title: long(&d["title"]), body: long(&d["body"]) };
                g.message = (!m.title.is_empty() || !m.body.is_empty()).then_some(m);
            }
            _ => {}
        }
        g.changed = self.voice != before;
        g
    }
}

/// The same message can arrive from Discord and from Windows. Recognises the second one.
#[derive(Default)]
pub struct Twins(Vec<(bool, String, u64)>);
const TWIN_MS: u64 = 8000;
impl Twins {
    /// `direct`: from Discord itself. True when the other way already brought it.
    pub fn seen(&mut self, direct: bool, body: &str, now: u64) -> bool {
        let key: String = body.chars().filter(|c| c.is_alphanumeric()).take(80).collect::<String>().to_lowercase();
        self.0.retain(|x| now.saturating_sub(x.2) < TWIN_MS);
        if let Some(i) = self.0.iter().position(|x| x.0 != direct && x.1 == key) {
            self.0.remove(i);
            return true;
        }
        self.0.push((direct, key, now));
        self.0.truncate(50);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(id: &str, nick: &str, mute: bool) -> Value {
        json!({"voice_state":{"mute":false,"deaf":false,"self_mute":mute,"self_deaf":false,"suppress":false},
               "user":{"id":id,"username":"u"},"nick":nick,"volume":100,"mute":false})
    }
    fn event(evt: &str, data: Value) -> Value {
        json!({"cmd":"DISPATCH","evt":evt,"data":data})
    }
    fn events(v: &[Value], cmd: &str) -> Vec<String> {
        v.iter().filter(|x| x["cmd"] == cmd).map(|x| format!("{} {}", x["evt"].as_str().unwrap_or(""), x["args"]["channel_id"].as_str().unwrap_or("")).trim().to_owned()).collect()
    }
    fn joined() -> Client {
        let mut c = Client::default();
        c.begin(&json!({"scopes":["rpc"]}), false);
        let g = c.receive(&json!({"cmd":"GET_SELECTED_VOICE_CHANNEL","data":{"id":"7","name":"Lounge","voice_states":[state("2","Zed",false),state("1","ada",true)]}}));
        assert!(g.changed);
        assert_eq!(events(&g.send, "SUBSCRIBE"), ["VOICE_STATE_CREATE 7", "VOICE_STATE_UPDATE 7", "VOICE_STATE_DELETE 7"]);
        c
    }
    fn names(c: &Client) -> Vec<&str> {
        c.voice.channel.iter().flat_map(|c| &c.people).map(|p| p.name.as_str()).collect()
    }

    #[test]
    fn frames_carry_kind_and_length() {
        let f = frame(HANDSHAKE, br#"{"v":1}"#);
        assert_eq!(header(f[..8].try_into().unwrap()), Some((0, 7)));
        assert_eq!(header([1, 0, 0, 0, 255, 255, 255, 255]), None, "absurd length");
    }

    #[test]
    fn encodings() {
        // Example of RFC 7636, appendix B.
        let b = [116, 24, 223, 180, 151, 153, 224, 37, 79, 250, 96, 125, 216, 173, 187, 186, 22, 212, 37, 77, 105, 214, 191, 240, 91, 88, 5, 88, 83, 132, 141, 121];
        assert_eq!(base64url(&b), "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
        assert_eq!((base64url(b"a"), base64url(b"ab")), ("YQ".into(), "YWI".into()));
        assert_eq!(form(&[("a", "x y"), ("redirect_uri", REDIRECT)]), "a=x%20y&redirect_uri=http%3A%2F%2F127.0.0.1");
        assert!(valid_id("192741864418312192") && !valid_id("19274186441831219x") && !valid_id("12"));
    }

    #[test]
    fn people_come_go_and_speak() {
        let mut c = joined();
        assert_eq!(names(&c), ["ada", "Zed"]);
        assert!(c.voice.channel.as_ref().unwrap().people[0].muted);
        assert!(!c.receive(&event("SPEAKING_START", json!({"user_id":"2"}))).changed, "not on screen");
        assert_eq!(events(&c.watch(true), "SUBSCRIBE"), ["SPEAKING_START 7", "SPEAKING_STOP 7"]);
        assert!(c.watch(true).is_empty());
        assert!(c.receive(&event("SPEAKING_START", json!({"user_id":"2"}))).changed);
        c.receive(&event("VOICE_STATE_CREATE", state("3", "Mia", false)));
        c.receive(&event("VOICE_STATE_UPDATE", state("2", "Zed", false)));
        assert_eq!(names(&c), ["ada", "Mia", "Zed"]);
        assert!(c.voice.channel.as_ref().unwrap().people[2].speaking, "an update keeps the light on");
        c.watch(false);
        assert!(!c.voice.channel.as_ref().unwrap().people[2].speaking);
        c.receive(&event("VOICE_STATE_DELETE", state("1", "ada", true)));
        assert_eq!(names(&c), ["Mia", "Zed"]);
    }

    #[test]
    fn changing_and_leaving_a_channel_moves_the_subscriptions() {
        let mut c = joined();
        let g = c.receive(&event("VOICE_CHANNEL_SELECT", json!({"channel_id":"8","guild_id":"1"})));
        assert_eq!(g.send[0]["cmd"], "GET_SELECTED_VOICE_CHANNEL");
        let g = c.receive(&json!({"cmd":"GET_SELECTED_VOICE_CHANNEL","data":{"id":"8","name":"B","voice_states":[]}}));
        assert_eq!((events(&g.send, "UNSUBSCRIBE").len(), events(&g.send, "SUBSCRIBE").len()), (3, 3));
        let g = c.receive(&event("VOICE_CHANNEL_SELECT", json!({"channel_id":null,"guild_id":null})));
        assert_eq!(events(&g.send, "UNSUBSCRIBE")[0], "VOICE_STATE_CREATE 8");
        assert_eq!(c.voice.channel, None);
        assert!(!c.receive(&json!({"cmd":"GET_SELECTED_VOICE_CHANNEL","data":null})).changed);
    }

    #[test]
    fn mute_and_deafen() {
        let mut c = joined();
        assert_eq!(c.mute(true)["args"], json!({"mute":true}));
        c.receive(&event("VOICE_SETTINGS_UPDATE", json!({"mute":true,"deaf":true})));
        assert!(c.voice.mute && c.voice.deaf);
        assert_eq!(c.mute(false)["args"], json!({"mute":false,"deaf":false}));
        assert!(!c.receive(&json!({"cmd":"SET_VOICE_SETTINGS","evt":"ERROR","data":{"code":4006,"message":"x","mute":false}})).changed);
        c.receive(&json!({"cmd":"SET_VOICE_SETTINGS","data":{"input":{},"mute":false}}));
        assert!(!c.voice.mute && c.voice.deaf, "fields that are not mentioned stay");
    }

    #[test]
    fn sharing_and_sounds_are_optional() {
        let mut c = joined();
        assert_eq!(c.voice.sharing, None);
        assert!(!c.receive(&event("SCREENSHARE_STATE_UPDATE", json!({"active":true}))).changed);
        let v = c.begin(&json!({"scopes":["rpc","rpc.screenshare.read","rpc.screenshare.write"]}), true);
        assert!(events(&v, "SUBSCRIBE").contains(&"NOTIFICATION_CREATE".into()));
        c.receive(&event("SCREENSHARE_STATE_UPDATE", json!({"active":true})));
        assert_eq!(c.voice.sharing, Some(true));
        assert_eq!((c.share(None)["args"].clone(), c.share(Some(5))["args"].clone()), (json!({}), json!({"pid":5})));
        c.receive(&json!({"cmd":"GET_SOUNDBOARD_SOUNDS","data":[{"sound_id":"1","guild_id":"0","name":"quack"},{"sound_id":"2","guild_id":"9","name":"mine"},{"sound_id":"3","name":"gone","available":false},{}]}));
        let s = c.voice.sounds.clone();
        assert_eq!(s.len(), 2);
        assert_eq!(c.play(&s[0])["args"], json!({"sound_id":"1"}));
        assert_eq!(c.play(&s[1])["args"], json!({"sound_id":"2","guild_id":"9"}));
    }

    #[test]
    fn pictures_have_safe_addresses() {
        assert_eq!(avatar("12", &json!("a_9f")), "12/a_9f");
        for (id, h) in [("12", json!(null)), ("12", json!("../x")), ("12", json!("")), ("1/2", json!("ab")), ("", json!("ab")), ("12", json!("a?b"))] {
            assert_eq!(avatar(id, &h), "");
        }
    }

    #[test]
    fn nonsense_changes_nothing() {
        let mut c = joined();
        let before = c.voice.clone();
        for v in [json!(null), json!([]), json!({"cmd":"DISPATCH"}), event("VOICE_STATE_CREATE", json!({"user":5})), event("VOICE_STATE_CREATE", json!({})),
                  event("VOICE_SETTINGS_UPDATE", json!({"mute":"yes"})), event("NOTIFICATION_CREATE", json!({}))] {
            let g = c.receive(&v);
            assert!(!g.changed && g.message.is_none());
        }
        assert_eq!(c.voice, before);
    }

    #[test]
    fn a_message_is_shown_once() {
        let mut t = Twins::default();
        assert!(!t.seen(true, "Lunch at **12**?", 0));
        assert!(t.seen(false, "Lunch at 12?", 900), "Windows brings it too");
        assert!(!t.seen(true, "ok", 1000));
        assert!(!t.seen(true, "ok", 1500), "written twice is two messages");
        assert!(!t.seen(false, "ok", 20_000), "much later it is a new one");
    }
}
