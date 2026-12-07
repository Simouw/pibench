# Security audit

PiBench executes arbitrary student C/C++ code.  The security boundary is the
sandbox, not source inspection.

## Execution boundary

* `bwrap --unshare-all --die-with-parent --new-session` unshares user, PID,
  mount, IPC, UTS and network namespaces.
* The program sees read-only `/usr`, `/etc/ld.so.cache`, `/dev`, `/proc`, a
  writable session directory at `/work`, a private `/tmp`, the virtual
  WiringPi include/library and the read-only `/sys/bus/w1/devices` tree.
* No host `/sys`, no host GPIO, no network, no credentials, no home directory.
* rlimits: 2 GiB address space, 256 file descriptors, 64 MiB output files, no
  core dumps.  The program is killed as a process group.
* If bubblewrap is unavailable the runtime reports `sandbox: false`; the
  release acceptance suite requires the sandbox.

## Virtual w1 filesystem

* Created in the per-run session directory and bind-mounted read-only at
  `/sys/bus/w1/devices`.
* Contents are generated from simulated `OneWireReport` values, not host data.
* `w1_tree_is_read_only_and_host_sys_is_absent` runs inside the sandbox and
  checks that `/sys/kernel` and `/sys/firmware` are absent, the w1 tree is
  readable and `W_OK` is denied.
* Device directory names are derived from validated 64-bit ROMs; no user path
  is used to build a filesystem path.

## clangd

* Optional external process; not linked into PiBench.
* Workspace is generated under the per-session data directory.
* `--enable-config=0`; no `--query-driver`; no project-supplied compiler flags;
  sanitised environment.
* `compile_commands.json` is built from the same flags as the GCC build.
* The workspace is removed when the editor closes; clangd is killed.
* Tests cover safe file-name filtering and that no `.clangd` is generated.

## API

* Bound to `127.0.0.1`.
* Random per-launch bearer token; `/api` and `/ws` require it.  Static assets
  are public but contain no project data.
* Project IDs reject `/` and `..`; source file names reject path separators,
  hidden names and oversized content.
* clangd and execution limits are not controlled by project documents.

## Residual risks

* The system compiler, clangd and ngspice are trusted host tools.  A compiler
  or ngspice vulnerability is outside PiBench's sandbox boundary for the
  worker itself (the analog worker is a separate process).
* Host kernel/user-namespace bugs are outside the application.  The UI reports
  `sandbox: false` rather than silently pretending isolation.
* The browser UI is served only on loopback; the token is the boundary against
  other local web pages.
