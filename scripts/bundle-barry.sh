#!/bin/sh
# Copies the Barry tools and every library they need into an app bundle, so the app runs on a Mac
# that has none of Barry's dependencies (libusb, glib, gettext, libtar) installed.
# usage: scripts/bundle-barry.sh <barry build dir> <Barry.app>
set -e
SRC="$1"; APP="$2"; HERE="$(cd "$(dirname "$0")/.." && pwd)"
DEST="$APP/Contents/Resources/barry"
rm -rf "$DEST"; mkdir -p "$DEST/bin" "$DEST/sbin" "$DEST/lib" "$DEST/bbtheme"
cp "$HERE/resources/bbtheme.py" "$DEST/bbtheme/bbtheme.py"

/usr/bin/python3 - "$SRC" "$DEST" <<'PY'
import os, shutil, subprocess, sys
src, dest = sys.argv[1:3]
EXES = [("bin", n) for n in ("bidentify", "bjavaloader", "btool", "bio")] + [("sbin", "breset")]

def deps(path):
    out = subprocess.check_output(["otool", "-L", path], text=True).splitlines()[1:]
    return [l.split()[0] for l in out]

def system(d):
    return d.startswith(("/usr/lib/", "/System/")) or d.startswith("@loader_path")

def run(*a): subprocess.check_call(list(a), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

todo, libs = [], {}
for d, n in EXES:
    shutil.copy2(os.path.join(src, d, n), os.path.join(dest, d, n))
    os.chmod(os.path.join(dest, d, n), 0o755)
    todo.append((os.path.join(dest, d, n), "@loader_path/../lib/"))

while todo:
    path, prefix = todo.pop()
    for d in deps(path):
        if system(d): continue
        name = os.path.basename(d)
        real = d if os.path.exists(d) else os.path.join(src, "lib", name)
        if name not in libs:
            target = os.path.join(dest, "lib", name)
            shutil.copy2(os.path.realpath(real), target)
            os.chmod(target, 0o755)
            libs[name] = target
            run("install_name_tool", "-id", "@loader_path/" + name, target)
            todo.append((target, "@loader_path/"))
        run("install_name_tool", "-change", d, prefix + name, path)

# every file was edited, so every file needs a fresh (ad hoc) signature
for p in [os.path.join(dest, d, n) for d, n in EXES] + list(libs.values()):
    run("codesign", "--force", "--sign", "-", p)

bad = []
for p in [os.path.join(dest, d, n) for d, n in EXES] + list(libs.values()):
    for d in deps(p):
        if not system(d): bad.append((p, d))
if bad:
    sys.exit("unresolved dependencies: %r" % bad)
print("bundled %d tools and %d libraries" % (len(EXES), len(libs)))
PY
