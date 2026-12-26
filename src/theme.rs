//! Does a theme fit this phone? Pure functions, no USB.
//!
//! What the files actually tell us (checked on the 9780's own theme modules and two Plazmic theme packages):
//! - The phone's screen size is in the name of its built-in theme module: `net_rim_theme_BlackBerry6_480x360_b`.
//! - A theme package's `.cod` files carry the size of the screen they were drawn for in the wallpaper request,
//!   `x-object:/Image?src=wallpaper&width=480&height=360`. Other `width=&height=` pairs in the files are icons and
//!   status-bar pieces (90x68, 238x42 ...), so only the wallpaper one counts.
//! Nothing in the package states a minimum OS version in a form we can read reliably, so we do not claim one.

use std::collections::HashMap;
use std::path::Path;

pub type Size = (u32, u32);

/// Screen size of the phone, from the built-in theme module in the list `bjavaloader dir` gives.
pub fn screen_from_modules(modules: &[(String, String)]) -> Option<Size> {
    modules.iter().find_map(|(name, _)| {
        let rest = name.strip_prefix("net_rim_theme_")?;
        rest.split('_').find_map(|part| {
            let (w, h) = part.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
    })
}

/// The size a package was drawn for: the wallpaper request in the bytes of its `.cod` files.
/// Works on the raw bytes, so it sees stored (uncompressed) archive entries; a compressed one gives None.
pub fn size_from_bytes(data: &[u8]) -> Option<Size> {
    let mut seen: HashMap<Size, u32> = HashMap::new();
    let (key, mut i) = (b"src=wallpaper&width=", 0);
    while let Some(at) = find(&data[i..], key) {
        let start = i + at + key.len();
        i = start;
        let (w, after) = number(data, start);
        if !data[after..].starts_with(b"&height=") { continue; }
        let (h, _) = number(data, after + b"&height=".len());
        // a data byte can follow the last digit ("height=360" then "0"), which reads as 3600: no screen is that big
        if (1..=1600).contains(&w) && (1..=1600).contains(&h) { *seen.entry((w, h)).or_default() += 1; }
    }
    seen.into_iter().max_by_key(|(size, n)| (*n, size.0)).map(|(s, _)| s)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> { hay.windows(needle.len()).position(|w| w == needle) }

fn number(data: &[u8], from: usize) -> (u32, usize) {
    let digits = data[from.min(data.len())..].iter().take(5).take_while(|b| b.is_ascii_digit()).count();
    let n = std::str::from_utf8(&data[from..from + digits]).ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    (n, from + digits)
}

/// A theme folder (a backup) or a single file: look in every `.cod` directly inside it.
pub fn size_of_package(path: &Path) -> Option<Size> {
    const MAX: u64 = 64 << 20;
    let files: Vec<_> = if path.is_dir() {
        std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).collect()
    } else {
        vec![path.to_path_buf()]
    };
    let mut all: HashMap<Size, u32> = HashMap::new();
    for f in files.iter().filter(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("cod"))) {
        if f.metadata().map(|m| m.len()).unwrap_or(MAX + 1) > MAX { continue; }
        if let Some(size) = std::fs::read(f).ok().and_then(|d| size_from_bytes(&d)) { *all.entry(size).or_default() += 1; }
    }
    all.into_iter().max_by_key(|(s, n)| (*n, s.0)).map(|(s, _)| s)
}

#[derive(Debug, PartialEq)]
pub enum Fit {
    /// Drawn for this phone's screen size.
    Fits,
    /// Drawn for another screen size.
    Other(Size),
    /// The phone's size or the theme's size could not be read.
    Unknown,
}

pub fn fit(phone: Option<Size>, theme: Option<Size>) -> Fit {
    match (phone, theme) {
        (Some(p), Some(t)) if p == t => Fit::Fits,
        (Some(_), Some(t)) => Fit::Other(t),
        _ => Fit::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(names: &[&str]) -> Vec<(String, String)> { names.iter().map(|n| (n.to_string(), "1".into())).collect() }

    #[test]
    fn screen_comes_from_the_built_in_theme_module() {
        let mods = m(&["net_rim_plazmic_themereader", "net_rim_theme_BlackBerry6_480x360_b", "com_plazmic_theme_Eclipse"]);
        assert_eq!(screen_from_modules(&mods), Some((480, 360)));
        assert_eq!(screen_from_modules(&m(&["com_plazmic_theme_Eclipse", "net_rim_theme_Foo"])), None);
    }

    #[test]
    fn package_size_is_the_most_common_image_request() {
        // as found in the Heartstrings theme: the real request, a twin with a stray digit, and icon sizes
        let data = b"..x-object:/Image?src=wallpaper&width=480&height=360*..x-object:/Image?src=wallpaper&width=480&height=3600\
                     ..x-object:/EntryIcon?width=90&height=68..width=90&height=68..width=238&height=42..";
        assert_eq!(size_from_bytes(data), Some((480, 360)));
        assert_eq!(size_from_bytes(b"only icons: x-object:/EntryIcon?width=90&height=68"), None);
        assert_eq!(size_from_bytes(b"src=wallpaper&width=320&height=240"), Some((320, 240)));
        assert_eq!(size_from_bytes(b"src=wallpaper&width=320&height"), None); // truncated at the end must not panic
        assert_eq!(size_from_bytes(b"src=wallpaper&width=480&height="), None);
    }

    #[test]
    fn fit_says_unknown_rather_than_guessing() {
        assert_eq!(fit(Some((480, 360)), Some((480, 360))), Fit::Fits);
        assert_eq!(fit(Some((480, 360)), Some((320, 240))), Fit::Other((320, 240)));
        assert_eq!(fit(None, Some((480, 360))), Fit::Unknown);
        assert_eq!(fit(Some((480, 360)), None), Fit::Unknown);
    }
}
