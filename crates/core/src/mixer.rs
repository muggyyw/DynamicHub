//! Which volume controls of the Windows mixer belong to the program that is playing.
//! Windows names the two sides differently: media by application id, sound by process.

/// What is known about the process behind a volume control.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Owner {
    /// File name such as `Spotify.exe`.
    pub exe: String,
    /// Application id, for programs that came as a package.
    pub id: String,
}

/// `id` and `app`: application id and name as reported for the media.
pub fn belongs(o: &Owner, name: &str, id: &str, app: &str) -> bool {
    let same = |a: &str, b: &str| !a.is_empty() && a.eq_ignore_ascii_case(b);
    let bare = |s: &str| {
        let s = s.rsplit(['\\', '/']).next().unwrap_or(s);
        s.get(s.len().saturating_sub(4)..).filter(|e| e.eq_ignore_ascii_case(".exe")).map_or(s, |_| &s[..s.len() - 4]).to_owned()
    };
    let exe = bare(&o.exe);
    // Browsers append the profile to their id.
    let short = bare(id.rsplit('!').next().unwrap_or(id));
    let short = short.split('.').next().unwrap_or_default();
    same(&o.id, id) || same(&exe, short) || same(&exe, &bare(id)) || same(name, app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_player_behind_the_media() {
        let o = |exe: &str, id: &str| Owner { exe: exe.into(), id: id.into() };
        assert!(belongs(&o("Spotify.exe", ""), "Spotify", "Spotify.exe", "Spotify"));
        assert!(belongs(&o("Spotify.exe", ""), "x", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "y"));
        assert!(belongs(&o("Microsoft.Media.Player.exe", "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "", "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic", "Media Player"));
        assert!(belongs(&o("chrome.exe", ""), "Google Chrome", "Chrome.Profile 1", "Google Chrome"));
        assert!(belongs(&o("firefox.exe", ""), "Firefox", "308046B0AF4A39CB", "Firefox"));
        assert!(belongs(&o("vlc.exe", ""), "VLC media player", r"C:\Program Files\VideoLAN\VLC\vlc.exe", "vlc"));
    }

    #[test]
    fn never_takes_an_unrelated_program() {
        let o = |exe: &str| Owner { exe: exe.into(), id: String::new() };
        assert!(!belongs(&o("Discord.exe"), "Discord", "Spotify.exe", "Spotify"));
        assert!(!belongs(&o(""), "", "", ""), "unknown is not a match");
        assert!(!belongs(&o("game.exe"), "", "Spotify.exe", ""));
    }
}
