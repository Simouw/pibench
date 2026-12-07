# Architecture

## Goals and constraints

1. Execute **real compiled programs**, never interpret source.
2. Run locally with no paid service, account or network.
3. Keep the simulation engine independent of the frontend and of the frame
   rate.
4. Isolate student code from the host.
5. Reuse existing open-source implementations where they are genuinely usable
   (see [RESEARCH.md](RESEARCH.md)).

## Process and thread model

```
┌──────────────────────────── pibench-app (Tauri) ────────────────────────────┐
│  webview  ◀── http/ws ──┐                                                 │
│                         │                                                 │
│  ┌──────────────────────┴──────────┐   ┌─────────────────────────────┐   │
│  │ pibench-server (tokio)            │   │ Engine thread (std)         │   │
│  │  REST + WebSocket + static UI   │◀─▶│  doc, netlist, solver, pins │   │
│  │  project store, import, export  │   │  ISR registry, analyser     │   │
│  └──────────────┬──────────────────┘   └────────────▲────────────────┘   │
│                 │ Runtime (worker thread)           │ Cmd / Reply         │
│                 │  compile → spawn → accept socket   │                    │
│                 │  stdout/stderr readers             │                    │
│                 ▼                                    │                    │
│        bwrap sandbox ── Unix socket ── virtual wiringPi (C)              │
│           student ELF binary                                             │
└───────────────────────────────────────────────────────────────────────────┘
```

* **Engine thread** owns the authoritative document, netlist and pin state.
  It receives `Cmd` messages on a crossbeam channel and answers synchronous
  requests through a reply channel.  It is event driven: a solve happens when
  state changes, not on a timer or a video frame.  A 250 ms wake-up only checks
  for shutdown.
* **Server** (tokio) serves the UI and translates REST/WS into engine commands.
  Snapshots are broadcast as immutable `Arc<Snapshot>` values.
* **Runtime worker** compiles and supervises the program.  It accepts one IPC
  connection, forwards interrupt events from the bus, captures stdout/stderr and
  waits for the child.
* **C library** has a reader thread (replies + IRQ events), an ISR dispatch
  thread (user callbacks), and a write mutex.  User callbacks never run on the
  reader thread, so calling `digitalRead()` inside an ISR cannot deadlock.

## Wire protocol (C ↔ engine)

Transport: a Unix domain socket in the session directory, bind-mounted into the
sandbox at `/run/pibench/run.sock`.  Newline-delimited JSON.

Request:

```json
{"id":42,"op":"digital_write","pin":0,"value":1}
{"id":43,"op":"digital_read","pin":2}
{"id":44,"op":"isr","pin":2,"edge":3,"slot":0,"debounce_us":0}
```

Reply:

```json
{"id":43,"ok":true,"value":1}
{"id":44,"ok":false,"error":"wiringPiISR: GPIO 27 must be in INPUT mode"}
```

Asynchronous event:

```json
{"event":"irq","slot":0,"pin":27,"value":0,"edge":1,"ts_us":812345}
```

Pin numbers are sent **raw** together with the numbering mode selected by
`wiringPiSetup*()`; resolution to BCM happens once, in the engine.  Errors are
returned as strings, printed by the C library and surfaced in the UI.

## UI protocol (HTTP/WebSocket)

* `GET/PUT /api/project` — whole-document read/replace.  The UI owns the
  document; the server validates it and forwards it to the engine.
* `POST /api/run`, `/api/stop` — compile/execute control.
* `GET /api/state`, `/api/status` — snapshots and run status.
* `POST /api/interact` — press/release a button, flip a switch.
* `/api/projects/*` — save/list/open/delete JSON projects.
* `/api/export/source` — ZIP of unchanged sources + Makefile.
* `/api/import` — FZP/FZPZ/SVG import.
* `WS /ws` — `hello`, `snapshot`, `log`, `run_status`, `doc_changed`.

Every API and WS request requires the per-launch bearer token (header for
REST, query for WS).  The token is generated from `/dev/urandom`, injected into
the launch URL and stored in `sessionStorage`.

## Why Tauri hosts a localhost server

Tauri v2 provides the native window, lifecycle and packaging.  The workspace is
served by the same local server that exposes the API.  This was chosen over a
custom `tauri://` protocol because:

* WebSocket + REST have first-class browser APIs; no IPC bridge is needed.
* The identical application can be opened in a browser and driven by Playwright
  for end-to-end tests, without maintaining a second transport.
* Static assets, component SVGs and the API share one origin (no CORS or CSP
  relaxation).
* The desktop shell remains a thin, auditable layer.

## Sandbox

Compilation and execution both run under `bubblewrap`:

```
bwrap --unshare-all --die-with-parent --new-session
      --ro-bind /usr /usr --ro-bind /etc/ld.so.cache /etc/ld.so.cache
      --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64
      --dev /dev --proc /proc --tmpfs /tmp
      --bind <session> /work --chdir /work
      --ro-bind <virtual-wiringpi> /wiringpi
      --unshare-net
      /work/program
```

* User, PID, mount, IPC, UTS and network namespaces are unshared.
* The program is a new session leader, so `killpg` terminates every descendant.
* rlimits: 2 GiB address space, 256 file descriptors, 64 MiB files, no core.
* Only the session directory (sources, build output, IPC socket) is writable.
* The virtual library is statically linked, so no host library path is exposed.
* The child runs as the invoking user, never root.
* If bubblewrap is unavailable, the runtime falls back to rlimits only and the
  UI/health endpoint report `sandbox: false`.  The acceptance tests require
  bubblewrap.

## Build pipeline

1. Validate file names (no `/`, `\`, `..`, hidden names; allow `.c`, `.cc`,
   `.cpp`, `.cxx`, `.h`, `.hpp`, `.txt`, `.md`; ≤32 files, ≤512 KiB each).
2. Write sources to `<session>/src`.
3. Compile each translation unit with `cc`/`c++` (`-std=gnu11` / `-std=gnu++17`,
   `-O2 -g -Wall -Wextra`, `-I/wiringpi/include`).
4. Link with the static `libwiringpi.a` explicitly (never a shared library from
   the host).
5. Parse `file:line:col: severity: message` into structured diagnostics for
   Monaco and the Problems panel.
6. Execute under bubblewrap with `PIBENCH_SOCKET` pointing at the session socket.

Compilers time out after 120 s and are killed by process group.  Programs run
until they exit or the user stops them; stopping sends `SIGTERM`, waits 120 ms,
then `SIGKILL` to the whole group.

## Engine internals

1. **Netlist** — union-find over every terminal.  Wires merge terminals;
   component-internal buses (breadboard rows/rails, the Pi ground bus, the L293D
   ground pins) merge terminals.  Every root becomes a net.
2. **Circuit** — typed devices are extracted from the document and the
   component manifests: LEDs, resistors, switches, motors, batteries, L293D
   outputs, GPIO drivers/pulls, board rails.
3. **Solve** — nodal analysis over the nets that carry at least one device.
   See [SIMULATION.md](SIMULATION.md).
4. **Read-back** — pin levels from solved voltages, interrupt edges, component
   states, diagnostics, analyser edges.
5. **Snapshot** — an immutable serialisable structure published to the UI.

The document is recomputed on every edit; a typical circuit has fewer than 40
active nets, so a solve is sub-millisecond.

## Failure handling

* Engine panic → the process stays usable?  No: the engine thread is the core.
  It is written to avoid panics (no unwrap on user input); a panic would abort
  the app, and the test suite exercises malformed docs.
* C library socket loss → pending calls return errors, `digitalRead` returns 0
  and prints a diagnostic; the program keeps running as on a dead GPIO bus.
* Program hang → the Stop button kills the process group; the worker reaps,
  streams are drained, and GPIO state is reset.
* Compiler hang → killed after the timeout.
* Server restart → the UI WebSocket reconnects with backoff; the current project
  is persisted in `<data>/current.json` on every edit.

## Performance

* Event-driven solves; no per-frame electrical work.
* Snapshots are published only when state changes (plus 25 ms throttle), not at
  the UI frame rate.
* Sweeping 28 GPIO pins and 136 breadboard buses is cheap; the active-node set
  excludes unconnected holes.
* The analyser stores only transitions in a 65 536-entry ring; the UI receives
  at most 3 000 decimated edges per snapshot.
* Frontend: memoised part geometry, per-component state subscriptions, no
  re-render of breadboard geometry on snapshots.


## Hybrid analog worker (V1)

```
Engine thread ── JSON stdio ── pibench-analog (separate process)
     │                              │ dlopen(libngspice.so)
     │                              ▼
     │                         ngspice 47 transient
     └── GPIO sources / capacitor ICs / switch & pot values (alter)
         node voltages + sense currents (read back)
```

* The worker is spawned lazily only for circuits with analog devices.
* The netlist is rebuilt from the same `Netlist` graph; dynamic values are
  applied with `alter`, so the topology is loaded only when it changes.
* The worker owns a temp netlist file and the ngspice session; the engine never
  links libngspice, so a solver crash cannot take down the app.
* Worker stderr is forwarded to the console; failures become a Problems
  diagnostic and a digital fallback.
* Analog stepping is driven by the engine's 1 ms quiet loop (independent of the
  UI frame rate); snapshots remain throttled to 25 ms.
* A 1 ms write-coalescing window prevents a tight GPIO loop from paying one
  full solve+publish per write (2500 writes: 12.7 s -> 4 ms in the probe).


## Component architecture (PiBench expansion)

```
manifest.json ──▶ catalog registry ──▶ kernel
   │                 │                  ├─ analog stamp (ngspice)
   │                 │                  ├─ digital evaluation
   │                 │                  ├─ protocol transaction
   │                 │                  └─ interactive state
   └─ terminals, pin_types, limits, capability, parameters, schematic
```

* `crates/pibench-proto/src/manifest.rs` owns the declarative format.
* `crates/pibench-core/src/catalog.rs` is the single list of registered models
  and validates every bundled manifest at load.
* `circuit.rs` holds typed electrical configurations; `digital.rs` and
  `protocol.rs` hold their own kernels.  The dispatcher is deliberately one
  match per domain, so the electrical behaviour remains auditable.
* `scripts/gen-components.py` generates the PiBench artwork and manifests;
  Fritzing imports remain separate and visual-only until modelled.

## Hierarchical blocks

`block.rs` expands a block instance before `Netlist::build`:

* internal component ids are prefixed with the instance path;
* internal wires are rewritten;
* each port becomes a wire between the block shell terminal and the internal
  terminal;
* nesting recurses with a cycle/depth guard;
* the shell keeps a dynamic manifest so wires can terminate on it.

The expanded project is a normal flat circuit, so analog, digital and protocol
kernels need no knowledge of blocks.  The UI keeps the unexpanded project for
editing; the engine stores the expanded form for simulation.

## Protocol devices

`protocol.rs` implements I2C/SPI/UART device kernels.  A transaction updates
device state, then `sync_outputs` writes digital/analog/PWM drives for the next
electrical solve.  ADC channels read the solved net voltages.  Bit-banged
protocols are decoded from GPIO write events:

* 74HC595: DS is sampled on SHCP rising, latched on STCP rising.
* TM1638: STB frames a command/data stream, bits sampled on CLK rising.

This keeps the API path (`wiringPiSPIDataRW`) and the bit-banged path
electrically consistent.

## Timing and coalescing

`Engine::DigitalWrite` marks the state dirty and records an analyser edge.  If
any ISR or edge-triggered digital component exists (`edge_sensitive()`), it
settles immediately; otherwise the 1 ms quiet window coalesces redundant writes.
This preserves short pulses without paying a full solve per write in circuits
that cannot observe them.

## Instruments

`/api/measure` routes to `Engine::measurement`:

* voltage/power use the solved nets;
* current uses the component's branch model;
* resistance/continuity build a separate passive network with sources zeroed
  and inject 1 mA, exactly like an ohmmeter;
* diode test uses the modelled forward drop.

The DMM, scope and analyzer are UI clients of these APIs and of the recorded
edge stream; none of them synthesise readings.

## Consolidated release additions (December 2026)

### 1-Wire and DS18B20

`crates/pibench-core/src/onewire.rs` owns one open-drain bus per DQ net.  The
nestlist contains the DS18B20 terminals, but the bus model is driven by the
same GPIO transitions the student program produces.  The virtual WiringPi
client sends the WiringPi delay requested since the previous RPC (or local
elapsed time when no delay was used) as `gap_us`; the bus reconstructs reset,
write and read slots from those gaps without IPC or scheduling jitter.  Slaves only pull low; the external pull-up resistor
supplies the idle high level, so a missing pull-up and a missing device are
genuine electrical outcomes rather than special cases.

The DS18B20 model implements the 64-bit ROM (family 0x28, unique serial, CRC),
READ ROM, MATCH ROM, SKIP ROM, SEARCH ROM, ALARM SEARCH, CONVERT T, READ/WRITE
SCRATCHPAD, COPY SCRATCHPAD and READ POWER SUPPLY.  Conversion time is
93.75 ms << (resolution - 9); the scratchpad is quantised to the selected
resolution and the CRC is computed over bytes 0-7.  Parasite power is not
modelled and is documented as a limitation.

### Schematic representation

`Project.schematic` stores only visual state: per-instance placement/rotation,
orthogonal route points per wire id, zoom/pan and optional net labels.  It is
keyed by the same stable instance and wire ids as the document, so the
breadboard and schematic can never diverge electrically.  Switching views does
not touch the engine unless a layout is created for the first time; a running
program keeps its process, GPIO state, protocol state and simulation time.

`frontend/src/canvas/Symbols.tsx` derives a symbol geometry for every manifest
from its terminal ids, pin types and optional `schematic` metadata.  Generic
IC/module/block symbols, two-terminal passives, transistors, op-amps, gates,
power symbols and the 40-pin Raspberry Pi share that mapping, which guarantees
that rendered pins and netlist endpoints are the same points.  Routing is
orthogonal with junctions and optional live voltage badges.

### Export

`frontend/src/exportScene.ts` clones the live canvas SVG (breadboard or
schematic), strips editor-only affordances, inlines component artwork, builds a
tight viewBox and optionally adds a background/grid.  The same renderer that is
on screen therefore produces the export.  PNG is rasterised in the browser at
the requested scale; SVG is written as vector graphics.

### Dedicated block editor

`frontend/src/BlockEditor.tsx` edits a `BlockDef` in a separate modal with its
own undo/redo and navigation breadcrumb.  External pins have stable ids,
labels, order and direction; removing a pin that is still connected in a parent
instance is refused.  Saving replaces the definition in the project, after
which the existing `block::expand` path rebuilds every instance.  Import/export
packages include nested dependencies and remap ids on collision.

### clangd

`crates/pibench-server/src/lsp.rs` spawns one clangd per editor WebSocket in a
generated workspace.  It writes the project sources and a compilation database
that mirrors the real GCC build (`-std=gnu11`/`gnu++17`, the virtual WiringPi
include path and the same warning flags).  Project documents cannot supply
compiler flags, `.clangd` files or `--query-driver`; clangd runs with
`--enable-config=0`, no background index and a sanitised environment.  The
server proxies LSP frames over WebSocket; `frontend/src/lsp.ts` maps
completion, diagnostics, hover, signatures, definition, references, symbols,
rename and formatting into Monaco.  The editor stays mounted while other dock
tabs are visible, so switching tabs does not restart the server; project
changes create a fresh workspace and process, and closing the editor shuts the
child down.

### Virtual w1 filesystem

`runtime.rs` owns a `W1Fs` writer.  During `run_worker` it creates a fresh
session tree, writes the initial sensor files after `ProgramStarted`, and then
refreshes the tree from every engine snapshot while the child runs.  The tree is
bind-mounted read-only at `/sys/bus/w1/devices`.  The writer is a single thread,
uses atomic writes/renames and removes devices that disappear or lose power.
The host `/sys` is never touched.

### Examples browser

`frontend/src/ExamplesDialog.tsx` reads the normal project list, groups the
seeded examples into functional categories, and opens any project through the
same `openProject` API.  It is not a second application or a second project
store; it is a filtered view of the existing project library.

### pthread concurrency

Student programs are ordinary Linux processes and use the real pthreads
implementation.  The virtual WiringPi library keeps a bounded pending-request
table keyed by request id, a dedicated socket reader thread, a separate ISR
dispatch thread and a write mutex; replies are matched by id, never by arrival
order.  The engine processes commands serially, so concurrent GPIO/I2C/1-Wire
calls are interleaved at operation boundaries rather than corrupting each
other.  The integrated `15-multithreaded-hold` example runs an HC-SR04 thread,
a w1-filesystem temperature thread, LCD writes and an ISR-driven HOLD flag
concurrently and joins both threads on exit.  The release test asserts LCD
updates, HOLD/resume and clean shutdown.
