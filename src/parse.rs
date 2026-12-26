//! Parsers for Barry's text output. No USB, no processes: unit-testable.

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub pin: String,
    pub desc: String,
}

/// `bidentify` prints `0badf00d, RIM BlackBerry Device`. With no phone it prints
/// "No device selected, or PIN not found" (exit 1) or nothing at all: both mean "no phone".
pub fn parse_identify(stdout: &str, code: Option<i32>) -> Option<Device> {
    if code != Some(0) {
        return None;
    }
    stdout.lines().find_map(|l| {
        let (pin, desc) = l.trim().split_once(", ")?;
        let ok = pin.len() == 8 && pin.chars().all(|c| c.is_ascii_hexdigit());
        ok.then(|| Device { pin: pin.to_string(), desc: desc.trim().to_string() })
    })
}

/// `bjavaloader dir`: a line `  <module>` followed by `  0x<id> <version> <size> <date>`.
/// Port of bbtheme's `module_versions` (regex `^  (\S+)\s*\n\s+0x[0-9a-f]+ (\S+)`).
pub fn module_versions(out: &str) -> Vec<(String, String)> {
    let lines: Vec<&str> = out.lines().collect();
    let mut res = Vec::new();
    for i in 0..lines.len().saturating_sub(1) {
        let l = lines[i];
        let Some(name) = l.strip_prefix("  ") else { continue };
        let name = name.trim_end();
        if name.is_empty() || name.starts_with(char::is_whitespace) || name.contains(char::is_whitespace) {
            continue;
        }
        let mut next = lines[i + 1].split_whitespace();
        let (Some(id), Some(ver)) = (next.next(), next.next()) else { continue };
        if id.starts_with("0x") && id[2..].chars().all(|c| c.is_ascii_hexdigit()) {
            res.push((name.to_string(), ver.to_string()));
        }
    }
    res
}

#[derive(Clone, Debug, PartialEq)]
pub struct Handheld {
    pub model: String,
    pub os: String,
    pub platform: String,
}

/// `btool -d "Handheld Agent"`: only the block `HandheldAgent entry: 0x7000000` holds the OS version. Record 0x3000000
/// also says `Model:` but its `Version:` (5.17.0.7) is not the OS, so never take the first `Version:`.
pub fn parse_handheld(out: &str) -> Option<Handheld> {
    let mut lines = out.lines().skip_while(|l| !l.starts_with("HandheldAgent entry: 0x7000000 "));
    lines.next()?;
    let (mut model, mut os, mut platform) = (None, None, None);
    for l in lines.take_while(|l| !l.trim().is_empty()) {
        let l = l.trim();
        if let Some(v) = l.strip_prefix("Model:") { model = Some(v.trim().to_string()); }
        else if let Some(v) = l.strip_prefix("Version:") { os = Some(v.trim().trim_start_matches('v').to_string()); }
        else if let Some(v) = l.strip_prefix("Platform:") { platform = Some(v.trim().to_string()); }
    }
    Some(Handheld { model: model.filter(|m| !m.is_empty())?, os: os.filter(|v| !v.is_empty())?, platform: platform.unwrap_or_default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identify() {
        let d = parse_identify("0badf00d, RIM BlackBerry Device\n", Some(0)).unwrap();
        assert_eq!((d.pin.as_str(), d.desc.as_str()), ("0badf00d", "RIM BlackBerry Device"));
        assert_eq!(parse_identify("", Some(0)), None);
        assert_eq!(parse_identify("No device selected, or PIN not found\n", Some(1)), None);
        assert_eq!(parse_identify("0badf00d, RIM BlackBerry Device\n", Some(1)), None);
        assert_eq!(parse_identify("No device selected, or PIN not found\n", Some(0)), None);
        assert_eq!(parse_identify("", None), None);
    }

    #[test]
    fn handheld() {
        let out = "HandheldAgent entry: 0x3000000 (1)\n   Model: 9780\n   Version: 5.17.0.7\n\n\
                   HandheldAgent entry: 0x7000000 (1)\n   Model: 9780\n   Version: v6.0.0.294\n   Platform: 6.5.0.54\n\n";
        let h = parse_handheld(out).unwrap();
        assert_eq!((h.model.as_str(), h.os.as_str(), h.platform.as_str()), ("9780", "6.0.0.294", "6.5.0.54"));
        assert_eq!(parse_handheld("HandheldAgent entry: 0x3000000 (1)\n   Model: 9780\n   Version: 5.17.0.7\n"), None);
        assert_eq!(parse_handheld(""), None);
    }

    #[test]
    fn dir() {
        let listing = "Directory: 2/2 entries\n  Sudoku_v46_480x360                                \n\
                       \x20                           0x1b40 1.0.110000 5908480 Fri Nov 28 08:55:05 2008\n\
                       \x20 net_rim_theme_BlackBerry6_480x360_b               \n\
                       \x20                           0x21d3 6.0.0.2940 1812000 Thu Oct  7 07:32:39 2010\n";
        assert_eq!(
            module_versions(listing),
            vec![
                ("Sudoku_v46_480x360".to_string(), "1.0.110000".to_string()),
                ("net_rim_theme_BlackBerry6_480x360_b".to_string(), "6.0.0.2940".to_string()),
            ]
        );
        assert!(module_versions("").is_empty());
    }
}
