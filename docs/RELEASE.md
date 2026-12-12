# Release checklist

## Versioning

* Workspace version: `Cargo.toml` `[workspace.package] version`.
* Tag format: `vMAJOR.MINOR.PATCH`.
* The release workflow keys off `v*` tags.

## Pre-release

1. `./scripts/test-all.sh` → all checks pass.
2. `cargo test --workspace --all-targets` → 155 passed.
3. Frontend `npx tsc -b && npx vite build`.
4. Open the real desktop window (`./run.sh`) and the browser UI; inspect the
   breadboard, schematic, Examples browser, block editor and export dialogs.
5. Run the HOLD example and the w1 example with real interactive changes.
6. Check `docs/LIMITATIONS.md` against the actual behaviour.
7. Update `docs/FINAL-REPORT.md`, `docs/RELEASE-TRACKER.md`,
   `docs/COMPATIBILITY.md`, `docs/EXAMPLES.md`, `docs/VALIDATION.md`.
8. Commit and push to the GitLab `main`.

## Artifacts

`scripts/install.sh` installs a local release tree under `~/.local` (or
`$PREFIX`) containing the desktop binary, headless server, analog worker,
components, examples, web assets and virtual WiringPi.  The GitHub Actions
release workflow builds Linux `.deb`/AppImage, Windows NSIS/MSI and macOS DMG
bundles from `src-tauri/tauri.conf.json`.

## Runtime dependencies

* bubblewrap for the sandbox (required by acceptance tests; the UI reports when
  it is unavailable).
* GCC/G++ for student programs.
* libngspice for analog simulation (optional; the UI reports fallback).
* clangd for language intelligence (optional; the editor reports the install
  hint).
* A Chromium browser only for the automated UI suite, not for normal use.
