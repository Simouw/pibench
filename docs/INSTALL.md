# Installation

PiBench targets **Linux** first (Arch Linux is the tested distribution; any
Linux with the same libraries works).  Prebuilt **Windows** and **macOS**
bundles are produced from the same code; see the platform notes below.  It runs
entirely locally: no account, API key, cloud service or network access is
required at runtime.

## 0. Prebuilt bundles

Download the latest PiBench release:

* Linux: `PiBench_<version>_amd64.deb` or `PiBench_<version>_amd64.AppImage`
* Windows: `PiBench_<version>_x64-setup.exe` (NSIS) or `.msi`
* macOS: `PiBench_<version>_aarch64.dmg`

On Windows, student C programs are compiled with a GCC toolchain.  Install
[MSYS2](https://www.msys2.org/), run `pacman -S mingw-w64-x86_64-gcc`, and add
`C:\msys64\mingw64\bin` to `PATH` (or set `PIBENCH_CC` / `PIBENCH_CXX`).
Windows cannot use bubblewrap, so programs run without the sandbox.

## 1. Dependencies (Linux source build)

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

If this fails (for example inside a restricted container), PiBench still runs but
falls back to rlimits only and prints a warning.  The acceptance tests require a
working bubblewrap.

## 2. Build

The fastest path is the one-command launcher, which builds only what is
missing and then starts the app:

```bash
git clone <repository> pibench
cd pibench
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
cargo build -p pibenchd -p pibench-app -p pibench-analog
# or, for a faster runtime:
cargo build --release -p pibenchd -p pibench-app
```

The Tauri shell loads the UI from the local PiBench server, so the frontend must
be built before launching (or run Vite separately, see below).

## 3. Run

### Desktop application

```bash
./target/release/pibench-app
```

The window opens the local workspace.  The server picks an ephemeral port and a
fresh 192-bit token, printed to the terminal.

### Headless server (browser or automation)

```bash
./target/release/pibenchd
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
PIBENCH_PORT=7788 PIBENCH_AUTH=off cargo run -p pibenchd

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
$PREFIX/bin/pibench
$PREFIX/bin/pibenchd
$PREFIX/bin/pibench-analog        isolated libngspice worker
$PREFIX/lib/pibench/components/        component SVGs + manifests
$PREFIX/lib/pibench/virtual-wiringpi/  headers + libwiringpi.a
$PREFIX/lib/pibench/examples/          example projects
$PREFIX/lib/pibench/web/               frontend build
$PREFIX/lib/pibench/ngspice/           bundled libngspice (if fetched)
```

## 5. Environment variables

| Variable | Default | Meaning |
|---|---|---|
| `PIBENCH_PORT` | `7788` for `pibenchd`, `0` (ephemeral) for the desktop app | HTTP port |
| `PIBENCH_AUTH` | on | set to `off` to disable the bearer token (development only) |
| `PIBENCH_DATA_DIR` | `$XDG_DATA_HOME/pibench` | projects, current project, imports |
| `PIBENCH_LIBRARY` | resolved | component library directory |
| `PIBENCH_WIRINGPI_DIR` | resolved | directory with `include/` and `build/libwiringpi.a` |
| `PIBENCH_EXAMPLES` | resolved | example projects |
| `PIBENCH_STATIC_DIR` | resolved | frontend `dist` directory |
| `PIBENCH_SANDBOX` | on | set to `off` to disable bubblewrap (not recommended) |
| `PIBENCH_CC` | `cc` (`gcc` on Windows) | C compiler for student programs |
| `PIBENCH_CXX` | `c++` (`g++` on Windows) | C++ compiler and linker |
| `PIBENCH_ANALOG_WORKER` | resolved | path to the isolated analog worker |
| `PIBENCH_NGSPICE_LIB` | resolved | path to `libngspice` |

## 6. Tauri bundles

The desktop binary is the primary deliverable.  Bundles are built with the
Tauri CLI (installed as a frontend dev dependency):

```bash
./scripts/build-wiringpi-static.sh
npm --prefix frontend ci
npm --prefix frontend run build
./scripts/stage-sidecar.sh
npx --prefix frontend tauri build --bundles deb,appimage   # or nsis,msi / dmg
```

Bundles end up in `target/release/bundle/`.  The resource map in
`src-tauri/tauri.conf.json` ships `assets/components`, `virtual-wiringpi`,
`examples` and `frontend/dist`, and the analog worker is bundled as a sidecar.
`scripts/install.sh` remains the recommended no-root deployment for Linux lab
machines.

Releases are published automatically for tagged pushes (`v*`) by the `Release`
CI workflow, which builds Linux, Windows and macOS bundles.

## 7. Uninstall

Remove the binary directory entries and `$PREFIX/lib/pibench`; your projects
live in `~/.local/share/pibench` (or `$PIBENCH_DATA_DIR`) and are not touched.

## Optional clangd language intelligence

The editor works without clangd (Monaco syntax highlighting, compilation and
markers remain).  For completion, live diagnostics, hover, signatures,
definition/references, rename and formatting, install clangd:

```bash
sudo pacman -S clang        # Arch
sudo apt install clangd     # Debian/Ubuntu
```

PiBench looks for `clangd` on `PATH` (override with `PIBENCH_CLANGD`).  The
Code panel shows `clangd`, `clangd unavailable` or an error, with the reason in
the tooltip.  The language server is started per editor session, kept alive
while other dock tabs are visible, and terminated when the editor closes or the
project changes.  It runs with a generated compilation database; project files
cannot supply compiler flags or `.clangd` configuration.
