# Installation

Emurb targets **Arch Linux** (it also builds on any Linux with the same
libraries).  It runs entirely locally: no account, API key, cloud service or
network access is required at runtime.

## 1. Dependencies

```bash
sudo pacman -S --needed \
  base-devel rust nodejs npm gcc pkgconf \
  webkit2gtk-4.1 libsoup3 gtk3 \
  bubblewrap
```

| Package | Why |
|---|---|
| `rust` | engine, server and Tauri shell |
| `gcc` | compiles the student's C/C++ programs |
| `nodejs` + `npm` | builds the React frontend |
| `webkit2gtk-4.1`, `libsoup3`, `gtk3` | Tauri v2 webview |
| `bubblewrap` | sandbox for compiled programs and the compiler |
| `pkgconf` | Tauri build scripts |

Optional but recommended: **ngspice** (libngspice) for hybrid analog mode.
Either install it system-wide with `sudo pacman -S ngspice`, or fetch the
library without root:

```bash
./scripts/setup-analog.sh
```

Verify the sandbox works on your system:

```bash
bwrap --unshare-all --ro-bind /usr /usr --symlink usr/bin /bin \
      --symlink usr/lib /lib --symlink usr/lib64 /lib64 \
      --dev /dev --proc /proc --tmpfs /tmp /bin/true && echo sandbox OK
```

If this fails (for example inside a restricted container), Emurb still runs but
falls back to rlimits only and prints a warning.  The acceptance tests require a
working bubblewrap.

## 2. Build

The fastest path is the one-command launcher, which builds only what is
missing and then starts the app:

```bash
git clone <repository> emurb
cd emurb
./run.sh              # desktop; --headless for a browser URL, --debug for a faster first build
```

It checks for `cc`, `make`, `cargo`, `npm`, `node`, `pkg-config` and
`bubblewrap`, builds the virtual library, the frontend and the binaries when
needed, and falls back to the headless server when no graphical session is
available.

The explicit build is:

# 1. virtual wiringPi (static + shared library)
make -C virtual-wiringpi

# 2. frontend
cd frontend
npm install
npm run build
cd ..

# 3. Rust workspace (debug is fine for development)
cargo build -p emurbd -p emurb-app -p emurb-analog
# or, for a faster runtime:
cargo build --release -p emurbd -p emurb-app
```

The Tauri shell loads the UI from the local Emurb server, so the frontend must
be built before launching (or run Vite separately, see below).

## 3. Run

### Desktop application

```bash
./target/release/emurb-app
```

The window opens the local workspace.  The server picks an ephemeral port and a
fresh 192-bit token, printed to the terminal.

### Headless server (browser or automation)

```bash
./target/release/emurbd
```

It prints a tokenised URL such as:

```
http://127.0.0.1:7788/?token=...
```

Open it in any browser.  The token is stored in `sessionStorage` and stripped
from the address bar.

### Development

```bash
# terminal 1: backend on a fixed port, auth off for local iteration
EMURB_PORT=7788 EMURB_AUTH=off cargo run -p emurbd

# terminal 2: Vite dev server with API/WS proxying
cd frontend && npm run dev
# open http://127.0.0.1:5173/
```

The Vite config proxies `/api`, `/components` and `/ws` to port 7788, so the
browser still sees one origin.

## 4. Install into a prefix

```bash
./scripts/install.sh                  # ~/.local
PREFIX=/usr/local sudo ./scripts/install.sh
```

Layout produced by the installer (the application resolves these relative to
the executable):

```
$PREFIX/bin/emurb
$PREFIX/bin/emurbd
$PREFIX/bin/emurb-analog        isolated libngspice worker
$PREFIX/lib/emurb/components/        component SVGs + manifests
$PREFIX/lib/emurb/virtual-wiringpi/  headers + libwiringpi.a
$PREFIX/lib/emurb/examples/          example projects
$PREFIX/lib/emurb/web/               frontend build
$PREFIX/lib/emurb/ngspice/           bundled libngspice (if fetched)
```

## 5. Environment variables

| Variable | Default | Meaning |
|---|---|---|
| `EMURB_PORT` | `7788` for `emurbd`, `0` (ephemeral) for the desktop app | HTTP port |
| `EMURB_AUTH` | on | set to `off` to disable the bearer token (development only) |
| `EMURB_DATA_DIR` | `$XDG_DATA_HOME/emurb` | projects, current project, imports |
| `EMURB_LIBRARY` | resolved | component library directory |
| `EMURB_WIRINGPI_DIR` | resolved | directory with `include/` and `build/libwiringpi.a` |
| `EMURB_EXAMPLES` | resolved | example projects |
| `EMURB_STATIC_DIR` | resolved | frontend `dist` directory |
| `EMURB_SANDBOX` | on | set to `off` to disable bubblewrap (not recommended) |

## 6. Tauri bundles

The desktop binary is the primary deliverable.  An installable bundle can be
produced with the Tauri CLI:

```bash
cargo install tauri-cli --version '^2'
cargo tauri build            # .deb under src-tauri/target/release/bundle
```

The `scripts/install.sh` prefix install is the recommended way to deploy on a
lab machine without root.  When bundling, ship `assets/components`,
`virtual-wiringpi`, `examples` and `frontend/dist` as resources or copy them
into `lib/emurb` as the installer does.

## 7. Uninstall

Remove the binary directory entries and `$PREFIX/lib/emurb`; your projects
live in `~/.local/share/emurb` (or `$EMURB_DATA_DIR`) and are not touched.
