# Barry Desktop

<img src="docs/icon.png" width="96" align="right" alt="App icon">

A native macOS app for a BlackBerry Bold 9780 on OS 6. It puts a window on the open-source Barry
USB tools: see the phone, list and install apps, back up themes, take screenshots, make a full backup.

Single Rust binary (eframe/egui). It does not speak USB itself; it runs the Barry command-line tools, one at a time,
and shows their output word for word.

| | |
|---|---|
| ![Device](docs/screenshots/device.png) | ![Screenshot](docs/screenshots/screenshot.png) |
| ![Apps](docs/screenshots/apps.png) | ![Backup](docs/screenshots/backup.png) |

## What it does

| Page | Shortcut | What happens | Command underneath |
|---|---|---|---|
| Device | ⌘1 | PIN, model, OS version, platform, Java VM, hardware ID | `bidentify`, `btool -d "Handheld Agent"`, `bjavaloader deviceinfo` |
| Apps | ⌘2 | Lists modules on the phone; installs `.jad`, `.alx`, `.cod` files or folders; saves a module to a folder | `bjavaloader dir`, `bbtheme install`, `bjavaloader save` |
| Themes | ⌘3 | Reads the active theme; backs it up; restores a backup (untested on a phone) | `bbtheme current`, `backup`, `restore` |
| Screenshot | ⌘4 | Captures the phone's screen, shows it, saves it as PNG to a folder you choose | `bjavaloader screenshot` |
| Backup | ⌘5 | Full backup to `~/barry/backups`, verified before it is kept; lists existing backups | `bio -i device -A -o tar`, `gzip -t` |
| Reset USB | | Resets the USB side when the link gets stuck | `sbin/breset` |

⌘R refreshes. The model and OS come from the phone itself (the handheld agent record), not a lookup table; if the
phone does not answer they read "unknown" instead of a guess.

Left out on purpose: wipe, reset to factory, module erase, database restores, full restore, switching themes, and any
password entry.

## Requirements

- macOS 12 or later on Apple silicon (only target built and run).
- Barry 0.18.5 built natively in `~/barry`, so that `~/barry/bin/bidentify`, `bjavaloader`, `btool`, `bio`,
  `~/barry/sbin/breset` and `~/barry/bbtheme/bbtheme.py` exist. Barry is not part of this repository.
- Python 3 at `/opt/homebrew/bin/python3` (for `bbtheme`).
- Rust (stable, edition 2024) to build.

## Build and run

```sh
./bundle.sh          # cargo build --release, then wraps Barry.app and signs it ad hoc
open Barry.app
cargo test           # no phone needed
```

`python3 make_icon.py` redraws `icon.icns` and `docs/icon.png` (needs Pillow and `iconutil`).

## Staying connected

The USB link to old BlackBerrys is fragile, so the app is built around that:

- One USB job at a time on one worker thread; action buttons are disabled while a job runs, and the window cannot be
  closed mid-job.
- Cancel in the toolbar kills the running tool and everything it started.
- Every command has a timeout; on timeout the whole process group is stopped.
- If the phone answers `bidentify` but then refuses the next tool, Refresh resets the USB side once and asks again.
  Only read-only steps are retried; installs, restores and backups are never repeated on their own.
- While idle, a quiet check every 20 seconds notices the phone being plugged in or pulled out and refreshes.
- Backups are written as `.partial`, checked with `gzip -t`, and only then renamed. A failed one leaves no file.

## Design

Follows the system appearance. macOS look: traffic lights over a grouped sidebar, system blue as the one accent, keycap
shortcuts. The phone drawing is the one detailed element; it is painted in code and the app icon is drawn from the same
geometry. Windows metrics and fonts are in the code but have never been built or run.

## Architecture

See [ARCHITECTURE.md](ARCHITECTURE.md): UI, worker, job policy, a `Driver` trait with a Barry-tools implementation, and a
process runner. A native Rust driver would be a second implementation of that trait.

## Status

Tried on a real Bold 9780 from this app: finding the phone, model and OS, module list, screenshot. The remaining
operations use commands that were verified by hand but have not yet been run through the app on a phone: install,
save module, theme backup, full backup. Theme restore has not been tried at all.

## License

[MIT](LICENSE). Barry itself is a separate project under its own license.
