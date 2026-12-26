# Barry Desktop: architecture

A single Rust binary (eframe/egui) that drives a BlackBerry over USB by running the Barry command-line tools
in `~/barry`. The UI never touches USB.

```
 ui.rs  ──Job──▶  worker.rs  ──▶  jobs.rs  ──▶  driver.rs (trait Driver)  ──▶  runner.rs  ──▶ bin/* tools
   ▲                  │             policy        BarryCli: which tool,        spawn, stream,
   └────── Ev ◀───────┘                           which arguments, parsing     timeout, kill group
                  events.rs: Job, Ev, Kind, Sink, CANCEL        parse.rs: text → Device / Handheld / modules
```

| File | Owns | Knows nothing about |
|---|---|---|
| `events.rs` | `Job` (what the user asked), `Ev` (what came back), `Sink`, the `CANCEL` flag | processes, USB, egui |
| `parse.rs` | turning tool output into `Device`, `Handheld`, module lists | where the text came from |
| `runner.rs` | the only place a process is spawned: live log lines, timeout, cancel, kill of the whole process group, `quiet` mode | which tool it runs |
| `driver.rs` | `trait Driver` (the phone's operations) and `BarryCli`, its implementation on the Barry tools | the UI, job order |
| `jobs.rs` | what each `Job` means: Refresh call order, "a backup only counts once it verifies", cancel handling | how a tool is run |
| `worker.rs` | the one worker thread, the queue, the sink that wakes the UI | everything else |
| `ui.rs` | pages, painting, the phone drawing, confirmations | USB |

## First run

`tools_dir()` finds the Barry tools inside `Barry.app/Contents/Resources/barry`, else in `~/barry`. `Driver::preflight` runs on
every Refresh and turns anything missing (the tools, a usable Python 3 for `bbtheme`) into a plain sentence shown above the
page. Data goes to `~/Documents/Barry`, or `~/barry` if that already holds backups. `scripts/bundle-barry.sh` copies the tools
and their libraries into the app and rewrites their load paths.

## Rules the layers enforce

- **One USB job at a time.** There is one worker thread; the UI disables actions while a job runs and checks for
  the phone only when idle or on Refresh.
- **Refresh order is fixed.** `identify`, then `handheld` (`btool`), then `device_info`, then `modules`
  (`bjavaloader`). On the real phone `btool` fails with "requested mode not supported" after a `bjavaloader`
  call. `jobs.rs` has a test for it.
- **A backup is real only after it verifies.** It is written as `.tar.gz.partial`, checked with `gzip -t`,
  then renamed. A failure leaves no file.
- **Output is shown word for word,** except `btool -d "Handheld Agent"`, whose output holds the MEID/ESN. Its
  command line is logged and the output is not (`quiet`).
- **Absolute paths and an explicit working directory** for every command: a Finder-launched app has a minimal
  environment.
- **Left out on purpose:** wipe, resettofactory, module erase, database restores, full restore, theme set, any
  password entry.

## Why there is no native USB driver

The phone's protocol (Barry's reverse-engineered RIM Desktop protocol) is implemented in C++ in Barry 0.18.5 and
verified on this phone through its tools. A Rust rewrite could not be tested without writing to a real phone,
and the first bug would be someone's data. If one is ever written, it is a second `impl Driver`: `jobs.rs`,
the UI and the tests stay as they are. The fake driver in `jobs.rs` tests shows what the trait must satisfy.

## Tests (`cargo test`, no phone needed)

- `parse.rs`: real output from the 9780 for `bidentify`, `btool`, `bjavaloader dir`.
- `jobs.rs`: a fake `Driver` checks call order, the no-phone state, cancel, backup keep/drop, screenshots.
- `runner.rs`: real `/bin/sh` commands check streaming, exit codes, quiet mode, timeout killing child
  processes, a missing program.

Not covered by tests: the egui drawing, and anything that needs the phone (see the README, section 10, for what
has been tried on it).

## Platforms

macOS is the only built and run target. `runner.rs` falls back to killing only the direct child on non-Unix
systems, and `driver.rs` falls back to `python3` and `USERPROFILE`, but `/bin/date`, `/usr/bin/gzip` and
`/bin/kill` are Unix paths and the Barry tools are not built for Windows. The Windows look in `ui.rs` has
never been run.
