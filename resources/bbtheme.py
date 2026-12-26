#!/usr/bin/env python3
"""bbtheme: BlackBerry theme install / backup / restore over USB, on top of Barry's bjavaloader and btool.

  bbtheme current                 show the active theme module (read-only)
  bbtheme install <path>...       a theme's .jad, .alx, folder or .cod files -> phone
  bbtheme backup [module] [dir]   save a theme off the phone (default: the active one) as .cod + backup.jad + backup.alx
  bbtheme restore <dir>           put a backup folder back on the phone

Backups use the same JAD/ALX layout as BBSAK's "Backup Apps".
Switch themes on the phone (Options > Display > Screen Display > Theme): it overwrites theme settings written over USB.
"""
import os
import re
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path
from urllib.parse import urlparse

BIN = Path(__file__).resolve().parent.parent / "bin"
# Barry Desktop sets BARRY_THEMES_DIR so the bundled copy does not depend on a ~/barry folder
BACKUPS = Path(os.environ.get("BARRY_THEMES_DIR") or Path.home() / "barry" / "themes")


class Fail(Exception):
    pass


def tool(*args, cwd=None):
    r = subprocess.run([str(BIN / args[0]), *args[1:]], cwd=cwd, capture_output=True, text=True, errors="replace")
    if r.returncode != 0:
        raise Fail((r.stdout + r.stderr).strip() or f"{args[0]} failed")
    return r.stdout


def cods_from_jad(jad):
    """(cod path, expected size or None) for every RIM-COD-URL[-n] in a JAD, in order."""
    fields = {}
    for line in jad.read_text("latin-1").splitlines():
        if ":" in line:
            k, v = line.split(":", 1)
            fields[k.strip()] = v.strip()
    urls = sorted((int(k[12:] or 0), v) for k, v in fields.items() if re.fullmatch(r"RIM-COD-URL(-\d+)?", k))
    if not urls:
        raise Fail(f"{jad.name}: no RIM-COD-URL lines, so it isn't a BlackBerry COD descriptor")
    out = []
    for n, url in urls:
        size = fields.get("RIM-COD-Size" + (f"-{n}" if n else ""))
        out.append((jad.parent / Path(urlparse(url).path).name, int(size) if size and size.isdigit() else None))
    return out


def cods_from_alx(alx):
    # a theme from the internet is untrusted: an entity-expansion bomb needs a DOCTYPE, and no ALX has one
    head = Path(alx).read_bytes()[:65536].lower()
    if b"<!doctype" in head or b"<!entity" in head:
        raise Fail(f"{Path(alx).name}: refusing an ALX file with a DOCTYPE or entity declaration")
    filesets = list(ET.parse(alx).getroot().iter("fileset"))
    # shortcut: ALX files with per-device filesets aren't resolved; pass that device's folder or .cod files instead
    if len(filesets) != 1:
        raise Fail(f"{alx.name}: {len(filesets)} filesets (one per device model?). Pass the 9780's folder or .cod files directly.")
    fs = filesets[0]
    base = alx.parent / (fs.findtext("directory") or "").strip()
    names = (fs.findtext("files") or "").split()
    return [(base / (n if n.lower().endswith(".cod") else n + ".cod"), None) for n in names]


def resolve(paths):
    out = []
    for p in map(Path, paths):
        if p.is_dir():
            jads, alxs = sorted(p.glob("*.jad")), sorted(p.glob("*.alx"))
            many = jads if len(jads) > 1 else alxs if not jads and len(alxs) > 1 else None
            if many:  # never load every .cod from a folder that holds several apps/themes
                raise Fail(f"{p} has several descriptors ({', '.join(m.name for m in many)}); pass the one you want")
            if jads or alxs:
                p = (jads or alxs)[0]
            else:
                out += [(c, None) for c in sorted(p.glob("*.cod"))]
                continue
        ext = p.suffix.lower()
        out += cods_from_jad(p) if ext == ".jad" else cods_from_alx(p) if ext == ".alx" else [(p, None)]
    if not out:
        raise Fail("no .cod files found")
    problems = [f"missing: {c}" for c, _ in out if not c.is_file()]
    problems += [f"size mismatch: {c.name} is {c.stat().st_size} bytes, descriptor says {s} (wrong or damaged file?)"
                 for c, s in out if c.is_file() and s is not None and c.stat().st_size != s]
    if problems:
        raise Fail("\n".join(problems + ["(a JAD that points at web URLs needs those .cod files downloaded next to it)"]))
    return [c.resolve() for c, _ in out]


def hexdump_bytes(text):
    """Bytes back out of btool's raw record hex dump."""
    return bytes.fromhex("".join(re.findall(r"^\s+[0-9a-f]{8}: ((?:[0-9a-f]{2} ){1,16})", text, re.M)).replace(" ", ""))


def parse_active_theme(raw):
    """Theme module from the Options record that holds the active theme URL (2-byte big-endian length, then the URL).
    The "Theme Settings" DB is no good for this: it keeps a home-screen layout for every theme ever used."""
    m = re.search(rb"(..)java:/net\.rim\.device\.internal\.ui\.theme\.ThemeFactory\?ext=", raw, re.S)
    if not m:
        return None
    url = raw[m.end(1):m.end(1) + int.from_bytes(m.group(1), "big")]
    name = url.partition(b"?ext=")[2]
    return name.decode("latin-1") if re.fullmatch(rb"[\w$.-]+", name) else None


def current():
    theme = parse_active_theme(hexdump_bytes(tool("btool", "-d", "Options")))
    if not theme:
        raise Fail("couldn't find the active theme in the phone's Options database")
    return theme


def module_versions(listing):
    """{module: version} from `bjavaloader dir` output."""
    return dict(re.findall(r"^  (\S+)\s*\n\s+0x[0-9a-f]+ (\S+)", listing, re.M))


def backup_jad(module, version, size):
    return "\r\n".join([
        f"MIDlet-Name: {module}", f"MIDlet-Version: {version}", "MIDlet-Vendor: bbtheme backup",
        f"RIM-COD-Module-Name: {module}", f"RIM-COD-URL: {module}.cod", f"RIM-COD-Size: {size}", ""])


def backup_alx(module, version):
    return (f'<loader version="1.0">\n<application id="{module}">\n<name>{module}</name>\n'
            f'<version>{version}</version>\n<fileset Java="1.38">\n<files>{module}.cod</files>\n'
            '</fileset>\n</application>\n</loader>\n')


def backup(module=None, dest=None):
    module = module or current()
    if not re.fullmatch(r"[A-Za-z0-9_$][A-Za-z0-9_$.-]{0,127}", module):  # names come from the phone: never a path or an option
        raise Fail(f"refusing module name {module!r}")
    if module.startswith("net_rim"):
        raise Fail(f"{module} is built into the OS; only add-on themes can be saved and reinstalled")
    dest = Path(dest) if dest else BACKUPS / module
    version = module_versions(tool("bjavaloader", "dir")).get(module)
    if not version:
        raise Fail(f"no module called {module} on the phone (see: bjavaloader dir)")
    # Save into a scratch folder and move the result in: `bjavaloader save` truncates its output file first, so saving
    # straight into an existing backup would destroy it if the cable is pulled or the job is cancelled.
    with tempfile.TemporaryDirectory() as scratch:
        tool("bjavaloader", "save", module, cwd=scratch)  # siblings come back bundled in one multi-part .cod
        dest.mkdir(parents=True, exist_ok=True)
        shutil.move(str(Path(scratch) / f"{module}.cod"), str(dest / f"{module}.cod"))
    size = (dest / f"{module}.cod").stat().st_size
    (dest / "backup.jad").write_bytes(backup_jad(module, version, size).encode("latin-1"))  # write_text(newline=) needs Python 3.10
    (dest / "backup.alx").write_text(backup_alx(module, version))
    return dest


def install(paths):
    cods = resolve(paths)
    print("loading:", *[c.name for c in cods])
    print(tool("bjavaloader", "load", *map(str, cods)).strip())


def main(argv):
    cmd, args = (argv[0], argv[1:]) if argv else ("", [])
    if cmd == "current" and not args:
        print(current())
    elif cmd in ("install", "restore") and args:
        install(args)
    elif cmd == "backup" and len(args) <= 2:
        print("saved to", backup(*args))
    else:
        print(__doc__.strip())
        return 2
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except (Fail, OSError, ET.ParseError) as e:
        sys.exit(f"bbtheme: {e}")
