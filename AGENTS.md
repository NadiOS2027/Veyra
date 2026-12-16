# Veyra — Agent Working Rules

> Applies to work under the Veyra root. Initial baseline: 2026-11-29.
> This is an engineering policy, not a declaration that any module is implemented.

## 1. Read and inspect before changing

Read [PLAN.md](PLAN.md), [ARCHITECTURE.md](ARCHITECTURE.md), and
[DECISIONS.md](DECISIONS.md), then applicable module instructions and the actual
files relevant to the task. Refresh the filesystem and version-control status;
do not assume the initial empty-directory baseline still holds.

The initial inspection found nine empty directories, no source/build/test
files, and no Git work trees. As of Milestone 1 (2026-11-29), `veyra-compositor`
has an established Cargo build/lint/test skeleton documented in
[veyra-compositor/README.md](veyra-compositor/README.md), while the other eight
directories remain empty and no Git work trees exist. Do not invent build
commands or APIs for uninitialized modules, and do not initialize repositories
or scaffold source as a side effect of a documentation-only task.

Root documents define global boundaries. Module documents may specialize local
details. If instructions or designs conflict, identify the conflict and affected
interfaces; follow the current authorized user task and applicable higher-level
instructions rather than silently redefining the architecture.

## 2. Stay within the authorized change

- Preserve existing files, local edits and directory names. Following the explicit
  user renaming task on 2026-12-03 (ADR-013), the settings path is
  **`veyra-settings`** (formerly `veyra-setings`). Do not rename directories or
  migrate references without an explicit renaming task.
- Inspect before writing. Make the smallest coherent change; avoid unrelated
  formatting, dependency churn, generated files or broad refactors.
- Do not commit, publish, change system-wide configuration or operate another
  module merely because a local task exposed an opportunity to do so.
- For a root-document task, edit only the requested documents; do not add
  module scaffolds, source, manifests or Git metadata.
- If the scope includes multiple modules, enumerate the affected contracts and
  keep each change reviewable. Do not claim another agent/module has finished
  its work without inspecting its result.

## 3. Label evidence precisely

Use **verified fact**, **design target**, or **unverified hypothesis** in plans,
architecture notes and reports. For an implementation claim, provide a source
location plus relevant build/test/runtime evidence and its limits.

Separate “implemented,” “builds,” “tested,” and “works on named hardware.” A
dependency offering a protocol does not prove Veyra enables or correctly uses it.
Historical conversation, screenshots, theoretical estimates and user-reported
experiments may inform a hypothesis but are not locally reproduced results.

Report commands/checks actually performed, observed outcomes, skipped checks and
their reason. Never fabricate test output, measured performance, supported
applications, supported hardware, or completed milestones.

## 4. Respect ownership and interfaces

- `veyra-compositor` owns authoritative window/layout/input/output state and
  Prism. Qt/QML code must not become a rendering or window-policy dependency of
  the compositor.
- `veyra-shell` owns presentation and user actions, not a duplicate authoritative
  layout or settings database. `veyra-ui` owns reusable visual primitives.
- Services adapt system facilities; session owns desktop lifecycle; portals
  mediate standard desktop requests. Do not duplicate backend responsibilities
  in settings or first-party applications.
- Keep layout in logical coordinates. Use explicit transforms and types at
  render/output/input boundaries; never patch scale bugs with scattered
  multiplication factors or by changing only advertised output scale.
- Prefer standard protocols. For a new private interface, document owner,
  version, types/units, request/reply/events, capability discovery, errors,
  authorization and recovery before consumers depend on it.
- Do not freeze guessed socket paths, D-Bus names, protocol XML or configuration
  keys as existing APIs. Mark proposals until implemented and validated.
- **Official distribution identity (`Nadi OS`)**: `/etc/os-release` uses
  `ID=nadios`, `ID_LIKE=nixos`, and `NAME="Nadi OS"` (always includes
  the space). System-wide timezone/`/etc/locale.conf` mutation and out-of-the-box
  OS portal defaults are reserved for Nadi OS; first-party utilities omit the
  `Veyra ` brand prefix on Nadi OS (e.g. `Files` / `文件`) and retain it on
  other distributions (e.g. `Veyra Files` / `Veyra 文件`).

## 5. Configuration and failure behavior

Use one authoritative schema and owner per setting. GUI and file-based changes
must share validation, defaults, persistence and migration behavior. Document
the distinction between requested, applied and effective state; report rejected
or deferred changes. Do not write competing configuration stores.

Keep noncritical components independently restartable. Session startup should
use readiness rather than guessed delays. A shell restart must not intentionally
terminate ordinary clients. Locking is a security boundary: a decorative overlay
is not proof of a locked session, and lock-client failure must not expose content.

## 6. Implementation and validation standards

Rust/Smithay is the compositor direction; Qt 6/QML is the UI direction. Confirm
and pin actual upstream versions before writing API-dependent code. Keep unsafe
code and FFI localized with documented invariants. Use explicit error handling
and structured diagnostics; avoid logging sensitive clipboard or portal content.

Choose checks relevant to the change:

- Documentation: read back written files; check local links, names, consistency,
  evidence labels and unchanged scope. Do not claim a runtime test occurred.
- Rust code: `veyra-compositor` has documented formatting, clippy, build,
  unit, and headless protocol checks in [veyra-compositor/README.md](veyra-compositor/README.md);
  treat those as module-specific until other modules exist.
- UI code, once its build exists: validate QML/component loading and real input,
  focus, keyboard navigation, accessibility and Chinese/English behavior.
- Layout/coordinate code: cover scrolling/floating/fullscreen transitions,
  fractional origins, rounding, inverse transforms, output changes and input.
- Renderer changes: compare a correctness reference against the new path,
  including alpha, filters, color handling, damage, synchronization and fallback.
- Integration changes: exercise the actual producer/consumer contract, failure,
  reconnect, cancellation and permissions where applicable.

Use nested/headless development before taking over physical outputs. Validate
DRM/KMS, hotplug, GPU synchronization and power behavior on named hardware;
nested success alone does not establish standalone support.

Prism selects a rendering path per output. For an integer requested scale,
prefer native integer rendering: 27-inch 5K (`5120 × 2880`) at 2x has a
`2560 × 1440` logical desktop and a native `5120 × 2880` reference target. Do
not force an 8K scene or a supersampling resolve pass. Verify this path as well
as supersampling; mixed-display sessions must not inherit one global strategy.

For Prism benchmarks, record all conditions required by PLAN.md. Distinguish
render-target area, allocated memory, bandwidth estimates, GPU time, CPU time,
presentation latency and power. Never derive claimed utilization from theoretical
bandwidth. Preserve a native fractional fallback and compare it under the same
workload. Optimize only after a correct reference exists.

## 7. Keep documentation and reports useful

Update architecture and decision records when an authorized change affects a
boundary or durable policy. Do not silently convert proposals into accepted
decisions. Keep the source of each acceptance explicit. Record implementation
evidence separately from decision status.

Finish with the concrete files/behavior changed, checks and results, remaining
limitations, and any untouched or blocked work. Do not mark a phase complete
until its exit evidence exists. Avoid adding permissions or approval rituals
for routine work already authorized by the user.

## 8. Stable Dev-Host Testing, Host Sync, & Multi-Repo Push Workflow

Keep this canonical workflow verbatim across sessions so context compaction never
causes drift, broken lockfiles, or stale host switches. Let `DEV_ROOT="${DEV_ROOT:-$HOME/Developers}"`.

### 8.1 Repositories, Transport & Binary Cache (`NadiOS2027`)

| Local Directory | GitHub Remote (SSH) | Role |
|---|---|---|
| `$DEV_ROOT/Veyra` | `git@github.com:NadiOS2027/Veyra.git` | Upstream desktop (`veyra-*`, Nix flake + `nixosModules.veyra`) |
| `$DEV_ROOT/NadiOS` | `git@github.com:NadiOS2027/NadiOS.git` | NixOS distribution (`nadi-sysd`, `nadi-setup`, `modules/`, `iso`) |
| `$DEV_ROOT/NadiLink-Android` | `git@github.com:NadiOS2027/NadiLink-Android.git` | Android companion app + Rust JNI + KSU module (`org.nadios.link`) |
| `$DEV_ROOT/Nadi-Flatpak` | `git@github.com:NadiOS2027/nadi_flatpak.git` | Curated Flatpak OSTree repo (`https://flatpak.nadios.org/nadi.flatpakrepo`) |

- **Authoritative Nix binary cache:** **Cachix** (`https://nadios.cachix.org`,
  public key `nadios.cachix.org-1:eCTV3wz0gKzJ8rsEp0Hd6UvzoBgi05co8cG5Hq0xB8o=`).
  Do **not** reference Garnix (`cache.garnix.io`), which shut down in July 2026.

### 8.2 Execution & Git Hygiene Rules on the Dev Host

- **Host shell from agent sandbox:** Execute Nix, Git, and ADB commands on the
  host via `flatpak-spawn --host bash -lc '...'`.
- **Non-interactive Git:** Always set `GIT_PAGER=cat` and `GIT_TERMINAL_PROMPT=0`;
  push via **SSH** (`git@github.com:NadiOS2027/...`), never HTTPS passwords or unauthenticated `gh`.
- **Stage new files before Nix Flake commands:** Inside a Git-tracked Flake
  directory, Nix ignores untracked new files unless staged with `git add` first.
- **No leaked paths or binaries:** Never commit `/home/<user>/Developers`, secrets,
  `*.gpg` private keys, `target/`, `build/`, `.dart_tool/`, `jniLibs/*.so`,
  `*.apk`, `ksu-module/dist/*.zip`, or `result*`.

### 8.3 Per-Module Local Test & Build Matrix

- **Veyra modules (`$DEV_ROOT/Veyra`):**
  - Individual Nix package verification:
    `nix build --no-link --accept-flake-config path:"$DEV_ROOT/Veyra"#veyra-shell`
    (similarly for `#veyra-compositor`, `#veyra-services`, `#veyra-portal`,
    `#veyra-link`, `#veyra-session`, `#veyra-settings`, `#veyra-apps`).
  - Inside `nix develop` for `veyra-compositor`, `cargo test --offline --lib`
    requires Wayland/EGL runtime libs in `LD_LIBRARY_PATH` (extract from
    `/run/current-system/sw/bin/veyra-compositor` wrapper) to avoid `NoWaylandLib`.
- **NadiOS co-development (`$DEV_ROOT/NadiOS`):**
  - Test against local unpushed `Veyra` edits without dirtying `flake.lock`:
    `nix build -L --no-link --accept-flake-config --no-write-lock-file --override-input veyra path:"$DEV_ROOT/Veyra" .#nadi-sysd .#nadi-setup`
    (running `nadi-sysd` Rust unit tests in `checkPhase`).
  - Validate NixOS system evaluation via `.#nixosConfigurations.nadi-vm.config.system.build.vm.drvPath`
    and `.#nixosConfigurations.nadi-iso.config.system.build.isoImage.drvPath`
    (never evaluate `nadi-desktop.config.system.build.toplevel`, which is an
    intentionally filesystem-less template).
  - Syntax-check installer script: `bash -n nadi-setup/scripts/nadi-install-backend.sh`.
- **NadiLink-Android (`$DEV_ROOT/NadiLink-Android`):**
  - Run `./scripts/build-apk.sh` inside `nix develop --impure` (Rust workspace
    tests + `cargo-ndk` `arm64-v8a` + Android JUnit + `assembleDebug`) and
    `(cd android && ./gradlew packageKsuModule --no-daemon)`.
  - Any wire-protocol change in `nadi-link-core` must stay synchronized between
    `Veyra/veyra-link` and `NadiLink-Android/rust`.
- **Nadi-Flatpak (`$DEV_ROOT/Nadi-Flatpak`):**
  - Run `./scripts/build-local.sh` and `./scripts/publish-pages.sh --stage-only`
    (verifies Cloudflare Pages 25 MiB per-file and 20,000-file limits).

### 8.4 Dev-Host Live System Sync (`/var/lib/nadi/sources` + `/etc/nadi#nadi`)

On the development workstation, the active system builds from `/etc/nadi/flake.nix`,
which consumes local unpacked trees at `/var/lib/nadi/sources/{nixpkgs,m3shapes,veyra,nadi}`.
Never overwrite `/etc/nadi/custom.nix`, `hardware-configuration.nix`, or `filesystems.nix`,
and never expect `/etc/nadi` OTA self-updates to pull local uncommitted edits.

To test workspace changes live on the dev host (requires `sudo` on host):
1. Atomically mirror `$DEV_ROOT/Veyra` -> `/var/lib/nadi/sources/veyra` and
   `$DEV_ROOT/NadiOS` -> `/var/lib/nadi/sources/nadi` via `tar`, excluding
   `.git`, `target`, `build`, `.dart_tool`, `ephemeral`, `result`, and `result-*`
   (or run `sudo bash /tmp/nadi-host-migration/sync-nadi-sources.sh` when present).
2. **Mandatory lock refresh:** `sudo nix flake update veyra nadi --flake /etc/nadi`
   (skipping this causes `nixos-rebuild` to reuse stale `/etc/nadi/flake.lock` NAR hashes).
3. Switch the live system: `sudo nixos-rebuild switch --flake /etc/nadi#nadi`.

### 8.5 Multi-Repo Commit, Lock-Sync & SSH Push Protocol

Execute in strict order whenever changes touch `Veyra` and `NadiOS`:
1. **Verify & push `Veyra` first:** Check `grep` for leaked home paths/secrets,
   build modified Nix package(s), commit cleanly, and `git push origin main`.
2. **Update `NadiOS/flake.lock` next:** Inside `$DEV_ROOT/NadiOS`, stage files and run
   `nix flake update veyra --accept-flake-config` so `flake.lock` locks to the
   newly pushed `github:NadiOS2027/Veyra/<rev>`. Verify `flake.lock` contains zero
   `path:/home/...` entries.
3. **Verify & push `NadiOS`:** Run `nix build -L --no-link .#nadi-sysd .#nadi-setup`
   and `nix eval` for `nadi-vm` & `nadi-iso`, then commit and `git push origin main`.
4. **Independent companion repos (`NadiLink-Android`, `Nadi-Flatpak`):**
   Test locally, commit clean source-only diffs, and `git push origin main`.
5. **Release tags (`v*`):** Never create or push `v*` tags without explicit user
   authorization and green CI (`NadiOS` `v*` builds & publishes Live ISO;
   `NadiLink-Android` `v*` builds & publishes APK + KSU zip).
