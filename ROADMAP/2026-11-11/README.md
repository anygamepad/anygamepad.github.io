# anygamepad roadmap — 2026-11-11

Status: **superseded by [ROADMAP/2026-11-30/](../2026-11-30/README.md)**. Supersedes [ROADMAP/2026-11-01/](../2026-11-01/README.md).

## Changes from 2026-11-01

- **Re-baselined on 2026-11-11.** The first test campaign (H6) has not
  started: `data/test-reports/` holds only the example and
  `data/lab/inventory.toml` does not exist yet, so H6 starts at the new
  baseline and every task it blocks moves with it. M6 moves from
  2026-11-11 to 2026-11-21. The macOS backend (C6) has not started
  either, so the critical path moves by ten days: M4 on 2027-01-20 (was
  2027-01-10), M3 on 2027-01-08 (was 2026-12-29). The test lab and
  library chain keeps 7 days of slack, since it moved by as much.
- **P2 is in progress (blue), 3 days left of 20**, and renamed "Sync API
  and storage (Cloudflare Worker, D1)": the Worker stores the web app's
  test reports and activity logs
  ([ADR 0009](../../docs/adr/0009-sync-server-on-cloudflare-workers.md));
  device reports are left, and only P6 waits for them.
- **P5 is in progress, 1 day left of 10, and no longer waits for P2.**
  The workflow "Deploy server" deploys what P2 has; its first run, the
  repository variable `ANYGAMEPAD_SYNC_URL` and the data processing
  addendum are the owner's
  ([03-collection-pipeline.md](03-collection-pipeline.md#p5--hosting-backups-monitoring)).
  P2's device reports go out with one more run of the workflow.
- **Status update (2026-11-11, in place, same day):** C6 is in progress
  (blue), 5 days left of 25: the IOKit HID and GameController providers
  are written and build for macOS, the parts that need no Mac are tested
  on Linux, and CI's macOS runners start both providers; left are the
  owner's check on a Mac with real pads, rumble through Core Haptics and
  the fixes the check brings
  ([01-core-library.md](01-core-library.md#c6--macos-native-provider)).
  The critical path moves to the Windows backend and its virtual pads
  (t0 -> C5 -> A6/A7 -> A9 -> A10 -> M4): M4 on 2027-01-15 (2027-01-20
  above), M3 unchanged on 2027-01-08. The test lab and library chain now
  has 2 days of slack, the macOS chain (C6 -> A8) 15. In the same edit,
  05-desktop-app.md's upstream milestone for C6 gets the date its table
  gives (it kept 2026-11-26 from the 2026-11-01 version).
- **Status update (2026-11-12, in place, no date moves):**
  - H6 started: the owner's first test report (PAD-01, Chrome on macOS)
    brought fixes and test page features, merged with C6 in PR #20 and
    released in v0.0.6
    ([06-hardware-testing.md](06-hardware-testing.md#h6--first-test-campaign)).
  - Owner request: identifying the model must be transparent to the
    person (the best identity wins, granted WebHID pads reopen by
    themselves, the firmware is read when it changes nothing, no transport
    question or "Confirm" step when there is no doubt). A follow-up of H10
    and H4 with no new task ID, planned for the next session and done on
    2026-11-30 (status note in place), in
    `RECORD/2026-11-12.transparent-model-identification.completed.md`
    ([06-hardware-testing.md](06-hardware-testing.md#h10--automatic-detection)).
  - P5: the published build names the sync server (the repository
    variable `ANYGAMEPAD_SYNC_URL` is set; CI's build of 2026-11-11), so
    the owner ran the deployment; left: the data processing addendum
    ([03-collection-pipeline.md](03-collection-pipeline.md#p5--hosting-backups-monitoring)).
- **H7**: the HID report descriptor parser (`anygamepad-hid`) was merged
  (PR #16), so generic HID pads replay through it.
- The owner directions of 2026-10-14, 2026-10-31 and 2026-11-01 still
  apply: `germadev/motorust` as the library's first consumer (not
  re-planned, not urgent), local-first reports
  ([ADR 0007](../../docs/adr/0007-local-first-device-reports.md)), the
  test lab first ([06-hardware-testing.md](06-hardware-testing.md),
  [ADR 0008](../../docs/adr/0008-test-mode-and-test-reports.md)), and the
  lab inventory built from the test reports (F4).
- **Done in the 2026-11-01 version** (grey): F4 (the inventory from test
  reports) and W9 (the test mode's own WebAssembly module, then its own
  page at `/test/`).

## Vision

Gamepads lie about themselves. The same physical controller can expose a
different identity and a different input layout depending on:

- **Its mode**: many controllers switch between XInput, DirectInput, Nintendo
  Switch Pro Controller, DualShock 4/DualSense emulation, vendor modes
  (GuliKit, 8BitDo, ...), each with a different VID/PID and HID report layout.
- **The host OS**: Windows (XInput/HID/GameInput), Linux (evdev nodes created by
  `xpad`, `hid-playstation`, `hid-nintendo`, generic HID), and macOS (IOKit HID,
  GameController framework) each expose the device differently.
- **The transport**: USB, Bluetooth Classic and BLE often produce different
  report formats for the same device.
- **The browser**: the Gamepad API applies its own per-browser remapping, so
  Chromium, Firefox and Safari can disagree about the same pad on the same OS.

anygamepad normalizes all of this into **one canonical gamepad model**, and builds
a data loop to keep improving detection over time.

## Deliverables

| # | Deliverable | Detail |
|---|-------------|--------|
| 1 | **Rust library** (`anygamepad` crate) that Rust games embed to get normalized gamepad input, isolating them from device/mode/OS quirks. | [01-core-library.md](01-core-library.md), [02-device-database.md](02-device-database.md) |
| 2 | **Desktop app** (Windows, Linux, macOS) that detects controllers and exposes a **virtual controller** of a selectable type (Xbox 360, DualShock 4, DualSense, Switch Pro Controller, ...), similar to DS4Windows but multi-target and multi-OS. Performance-first native UI with an **always-on-top widget**. | [05-desktop-app.md](05-desktop-app.md) |
| 3 | **Web app** similar to hardwaretester.com/gamepad, built on the **anygamepad library compiled to WebAssembly**, that **collects reports of detected controllers** (kept locally and shared as GitHub issues first, synchronized with a database later; [ADR 0007](../../docs/adr/0007-local-first-device-reports.md)). Published on GitHub Pages at <https://anygamepad.github.io>. | [04-web-app.md](04-web-app.md), [03-collection-pipeline.md](03-collection-pipeline.md) |
| 4 | **Collection mode** in the desktop app, which gathers richer reports than the browser can (raw HID descriptors, OS driver info). | [05-desktop-app.md](05-desktop-app.md), [03-collection-pipeline.md](03-collection-pipeline.md) |

Every app also has a **test mode** that writes test reports: how the
project checks itself on real controllers, and the verified data behind
its profiles ([06-hardware-testing.md](06-hardware-testing.md)).
Cross-cutting groundwork lives in [00-foundations.md](00-foundations.md).

## Priorities

1. **Test lab** (owner request, 2026-10-31). Nine tasks have their code
   merged but were never tried on a real pad (C4, C15, C7, W3, A1, A2, A3,
   A5, A11); the first test campaign (H6, the owner's) closes them, and
   every later task is checked the same way. Both test modes are done and
   name the units (F4), so H6 can start now.
2. **Library 0.1.0** (M3): the Windows and macOS backends (C5, C6), SDL3
   and gilrs (C13, C14), arbitration (C12), and the profiles and mode
   detection built on test reports (D3, C8). C6 is written and waits
   for the owner's Mac; C5 (Windows) is now on the critical path and
   needs nothing from H6: it is the next task that is not the owner's.
3. **Desktop app** (M4): its own tasks have slack; its release waits for
   the library (C10) and the Windows and macOS backends.
4. The **web app** is live (M2) with its test mode at `/test/`; the
   compatibility page (H8) and sync (P2, P5, P6) come after.

## Input provider strategy

To support as many gamepads as possible, the library does not pick a single
input stack: it aggregates several **providers** and arbitrates between them
per physical device (C12).

| Provider | Platforms | Why |
|----------|-----------|-----|
| Native, own (C4-C7, C15) | Linux, Windows, macOS | Full control: modes, clones, own profiles, protocol drivers. |
| Web, own (C11) | Browser (WASM) | Gamepad API + WebHID; SDL3 does not target `wasm32-unknown-unknown`. |
| SDL3 (C13) | Linux, Windows, macOS | Widest existing coverage (SDL HIDAPI drivers + GameControllerDB). |
| gilrs (C14) | Linux, Windows, macOS | Pure-Rust fallback for games that cannot link C libraries. |

Each provider is a Cargo feature. Only one provider owns a given physical
device at a time (no duplicates, no competing handshakes); profiles can state
which provider handles a device best. In collection mode, every provider's view
of the device is recorded, so disagreements between them become data.

## The data loop

```mermaid
flowchart LR
    U[Users] -->|test controller| WEB[Web tester]
    U -->|collection mode| DESK[Desktop app]
    LAB[Test lab] -->|test mode| WEB
    LAB -->|test mode| DESK
    WEB -->|save| IDB[(IndexedDB)]
    DESK -->|save| FILES[(Report files)]
    WEB -->|test reports| TREP[(data/test-reports)]
    DESK -->|test reports| TREP
    IDB -->|share, with consent| ISSUE[GitHub issues]
    FILES -->|share, with consent| ISSUE
    IDB -.->|sync, after M2| API[Sync API]
    FILES -.->|sync, after M2| API
    API -.-> DB[(Reports DB)]
    ISSUE --> CUR[Curation tooling]
    DB -.-> CUR
    TREP --> CUR
    TREP -->|replay tests| LIB
    TREP -->|coverage| COMPAT[Compatibility page]
    CUR -->|reviewed profile PRs| PROF[Device profile database]
    PROF -->|embedded in| LIB[anygamepad library]
    LIB --> DESK
    LIB -->|WASM build| WEB
    LIB --> GAMES[Rust games]
```

Every iteration of the project should feed collected reports back into the
curated profile database, so detection gets better with each release.
Reports leave a device only when its owner shares them (ADR 0007); dashed
arrows come with the sync server (P2, P5, P6). Test reports are the
verified part of the loop: they say what the controller is and which
controls passed (ADR 0008).

## Planning assumptions

- The 2026-11-01 version was re-baselined on 2026-11-01. This version is
  re-baselined on **2026-11-11**: done tasks show their actual start and
  end (`Slack` = `done`), and every other task starts at the baseline at
  the earliest.
- Tasks **in progress** (blue) have their code merged and wait for real
  controllers or for the owner (P5): their bar starts when their blockers
  allow, and `Days` is what is left, followed by the original estimate
  (`3 (of 20)`). For the other tasks `Days` is the estimate, also for done
  tasks. Durations are **calendar days** of focused work per task.
- Workstreams are assumed to progress **in parallel**. With a single
  contributor the dates stretch (and done tasks so far took far less than
  their estimates), but the dependency graph (what blocks what) stays
  valid. Use the graph, not the dates, to decide what to pick up next.
- The critical path ends at milestone M4 (desktop 0.1.0). Projected end:
  **2027-01-15** (2027-01-10 at the end of the 2026-11-01 version).
- Slack is measured against M4 for every task, as in earlier versions.

## Master schedule

Task IDs are referenced by every detailed roadmap file. `after X Y` means the
task is **blocked** until X and Y are done. Critical-path tasks are marked
`crit`, tasks in progress `active`.

```mermaid
gantt
    dateFormat YYYY-MM-DD
    axisFormat %b %d
    title anygamepad master schedule (critical path in red, in progress in blue, done in grey)
    section Baseline
    Re-plan baseline :milestone, t0, 2026-11-11, 0d
    section Foundations
    F1 Cargo workspace, licensing, CI matrix :done, f1, 2026-10-10, 1d
    F2 Prior-art research spike :done, f2, 2026-10-10, 1d
    F3 Architecture decision records :done, f3, 2026-10-10, 1d
    F4 Lab inventory from test reports :done, f4, 2026-11-01, 1d
    section Core library and device database
    C1 Canonical gamepad model :done, c1, 2026-10-10, 3d
    C2 Device identity, fingerprint and provider trait :done, c2, 2026-10-10, 3d
    C4 Linux input backend (evdev + hidraw) :active, c4, after c1 c2 h6, 3d
    C5 Windows input backend (HID + XInput) :crit, c5, after c1 c2 t0, 30d
    C6 macOS input backend (IOKit HID + GameController) :active, c6, after c1 c2 t0, 5d
    C11 Web backend (Gamepad API + WebHID) and JS bindings :done, c11, 2026-10-13, 1d
    C13 SDL3 provider (incl. SDL HIDAPI drivers) :c13, after c1 c2 t0, 15d
    C14 gilrs provider (pure-Rust fallback) :c14, after c1 c2 t0, 10d
    C15 PlayStation input decoder (sans-IO) :active, c15, after c1 c2 h6, 2d
    C7 Native protocol drivers (PlayStation outputs and IMU, Switch Pro) :active, c7, after c4 c15, 7d
    C12 Multi-provider arbitration (dedup, priority) :c12, after c4 c13, 15d
    D1 Device profile format and JSON Schema :done, d1, 2026-10-14, 1d
    C3 Mapping engine :done, c3, 2026-10-14, 1d
    C9 Public API, docs and examples :c9, after c3 t0, 15d
    D2 SDL GameControllerDB importer :done, d2, 2026-10-14, 1d
    D3 Initial curated profiles (top devices) :d3, after d1 c4 f4 h6, 20d
    C8 Mode and clone detection heuristics :c8, after c3 c4 d3 h9, 20d
    D4 Profile embedding and runtime overrides :done, d4, 2026-10-25, 1d
    C10 Library 0.1.0 release :c10, after c5 c6 c7 c8 c9 c11 c12 c14 d4, 5d
    section Collection pipeline
    P1 Device report schema (shared crate) :done, p1, 2026-10-14, 1d
    P2 Sync API and storage (Cloudflare Worker, D1) :active, p2, after p1 t0, 3d
    P3 Privacy, consent, data retention policy :done, p3, 2026-10-14, 1d
    P4 Curation tooling (reports to profile PRs) :p4, after p1 d1 h1 t0, 20d
    P5 Hosting, backups, monitoring :active, p5, after t0, 1d
    section Web app
    W1 Web app scaffolding and WASM build pipeline :done, w1, 2026-10-13, 1d
    W2 Live tester on the core web backend :done, w2, 2026-10-13, 1d
    W8 Tester layout and device drawings :done, w8, 2026-10-14, 1d
    W3 WebHID mode with PlayStation decoding :active, w3, after w2 c15 w8 h6, 2d
    W4 Guided mapping wizard (shared with desktop) :done, w4, 2026-10-14, 1d
    W5 Normalized view (mapping engine + profiles) :done, w5, 2026-10-21, 4d
    W6 Local report store, sharing and consent flow :done, w6, 2026-10-14, 11d
    W7 Public launch of the web tester :done, w7, 2026-10-25, 1d
    section Hardware testing
    H1 Test report format :done, h1, 2026-10-31, 1d
    H2 Controller catalog and lab inventory format :done, h2, 2026-10-31, 1d
    H10 Automatic detection of the pad, model, mode and transport :done, h10, 2026-10-31, 1d
    H3 Test runner and test plans (sans-IO) :done, h3, 2026-10-31, 1d
    H4 Test mode in the web app :done, h4, 2026-11-01, 1d
    H5 Test mode in the desktop app :done, h5, 2026-11-01, 1d
    H6 First test campaign (closes the implemented tasks) :h6, after h4 h5 f4, 10d
    H7 Replay tests from test reports :h7, after h3 t0, 7d
    H8 Coverage matrix and compatibility page :h8, after h1 f4, 7d
    H9 Collection campaign (every pad, mode, transport and OS) :h9, after h6, 20d
    section Milestones
    M1 Core runs in the browser :milestone, done, m1, 2026-10-25, 0d
    M2 Web tester live and collecting :milestone, done, m2, 2026-10-25, 0d
    M6 Test lab running :milestone, m6, after h6, 0d
    M3 Library 0.1.0 :milestone, m3, after c10, 0d
    section Desktop app
    A1 App shell (UI toolkit, tray, settings) :active, a1, after f3 m2 h6, 2d
    A4 Virtual pad abstraction and emulated profiles :done, a4, 2026-10-30, 1d
    A5 Linux virtual output (uinput + UHID) :active, a5, after a4 c4, 3d
    A7 Windows virtual output via ViGEmBus (X360, DS4) :crit, a7, after a4 c5, 15d
    A8 macOS virtual output (IOHIDUserDevice) :a8, after a4 c6, 25d
    A2 Device list and live view :active, a2, after a1 c4, 2d
    A3 Collection mode :active, a3, after a2 w4 p1 p3, 5d
    A6 Physical device hiding (grab/HidHide/seize) :crit, a6, after a5 c5 c6, 15d
    A11 Always-on-top input widget (overlay) :active, a11, after a2, 3d
    A9 Packaging and code signing :crit, a9, after a3 a6 a7 a8 a11, 15d
    A10 Desktop app 0.1.0 release :crit, a10, after a9 c10, 5d
    M4 Desktop app 0.1.0 :milestone, crit, m4, after a10, 0d
    section Report sync
    P6 Report sync in the web and desktop apps :p6, after p2 w6 a3, 10d
    M5 Reports synchronized :milestone, m5, after p5 p6, 0d
```

### Critical path

The zero-slack chain from the baseline to the desktop release (M4):

1. t0 -> C5 -> A6 -> A9 -> A10 -> M4
2. t0 -> C5 -> A7 -> A9 -> A10 -> M4

The Windows backend (C5), the Windows virtual pads (A7) and the hiding of
physical devices (A6, which waits for C5) set the desktop release since
C6 was written (status update of 2026-11-11). The test lab and the
library (H6 -> C4 -> D3 -> C8 -> C10) have 2 days of slack, the macOS
chain (C6 -> A8) 15, H9 5. Everything else has slack (see the `Slack`
column in each detailed file).

## Dependency graph (who blocks whom)

An arrow `X --> Y` means **X blocks Y**. Red nodes are on the critical path,
blue nodes are in progress, grey nodes are done.

```mermaid
flowchart LR
    subgraph foundations[Foundations]
        f1[F1]
        f2[F2]
        f3[F3]
        f4[F4]
    end
    subgraph core_library[Core library]
        c1[C1]
        c2[C2]
        c4[C4]
        c5[C5]
        c6[C6]
        c11[C11]
        c13[C13]
        c14[C14]
        c3[C3]
        c15[C15]
        c7[C7]
        c12[C12]
        c9[C9]
        c8[C8]
        c10[C10]
    end
    subgraph device_database[Device database]
        d1[D1]
        d2[D2]
        d3[D3]
        d4[D4]
    end
    subgraph collection_pipeline[Collection pipeline]
        p1[P1]
        p2[P2]
        p3[P3]
        p4[P4]
        p5[P5]
        p6[P6]
    end
    subgraph web_app[Web app]
        w1[W1]
        w2[W2]
        w8[W8]
        w3[W3]
        w4[W4]
        w5[W5]
        w6[W6]
        w7[W7]
        w9[W9]
    end
    subgraph hardware_testing[Hardware testing]
        h1[H1]
        h2[H2]
        h3[H3]
        h4[H4]
        h5[H5]
        h6[H6]
        h7[H7]
        h8[H8]
        h9[H9]
        h10[H10]
    end
    subgraph desktop_app[Desktop app]
        a1[A1]
        a4[A4]
        a5[A5]
        a7[A7]
        a8[A8]
        a2[A2]
        a3[A3]
        a6[A6]
        a11[A11]
        a9[A9]
        a10[A10]
    end
    subgraph milestones[Milestones]
        m1{{M1}}
        m2{{M2}}
        m3{{M3}}
        m4{{M4}}
        m5{{M5}}
        m6{{M6}}
    end
    f2 --> f3
    f2 --> f4
    h2 --> f4
    h4 --> f4
    h5 --> f4
    f1 --> c1
    f3 --> c1
    f3 --> c2
    c1 --> c4
    c2 --> c4
    h6 --> c4
    c1 --> c5
    c2 --> c5
    c1 --> c6
    c2 --> c6
    c1 --> c11
    c2 --> c11
    c1 --> c13
    c2 --> c13
    c1 --> c14
    c2 --> c14
    c1 --> c3
    d1 --> c3
    c1 --> c15
    c2 --> c15
    h6 --> c15
    c4 --> c7
    c15 --> c7
    c4 --> c12
    c13 --> c12
    c3 --> c9
    c3 --> c8
    c4 --> c8
    d3 --> c8
    h9 --> c8
    c5 --> c10
    c6 --> c10
    c7 --> c10
    c8 --> c10
    c9 --> c10
    c11 --> c10
    c12 --> c10
    c14 --> c10
    d4 --> c10
    c2 --> d1
    d1 --> d2
    d1 --> d3
    c4 --> d3
    f4 --> d3
    h6 --> d3
    d1 --> d4
    c3 --> d4
    c2 --> p1
    d1 --> p1
    p1 --> p2
    p1 --> p3
    p1 --> p4
    d1 --> p4
    h1 --> p4
    p2 --> p6
    w6 --> p6
    a3 --> p6
    f1 --> w1
    f3 --> w1
    w1 --> w2
    c11 --> w2
    w2 --> w8
    w2 --> w3
    c15 --> w3
    w8 --> w3
    h6 --> w3
    w2 --> w4
    w2 --> w5
    c3 --> w5
    d2 --> w5
    d4 --> w5
    w4 --> w6
    p1 --> w6
    p3 --> w6
    w5 --> w7
    w6 --> w7
    h4 --> w9
    f3 --> a1
    m2 --> a1
    h6 --> a1
    c1 --> a4
    m2 --> a4
    a4 --> a5
    c4 --> a5
    a4 --> a7
    c5 --> a7
    a4 --> a8
    c6 --> a8
    a1 --> a2
    c4 --> a2
    a2 --> a3
    w4 --> a3
    p1 --> a3
    p3 --> a3
    a5 --> a6
    c5 --> a6
    c6 --> a6
    a2 --> a11
    a3 --> a9
    a6 --> a9
    a7 --> a9
    a8 --> a9
    a11 --> a9
    a9 --> a10
    c10 --> a10
    p1 --> h1
    d1 --> h2
    h1 --> h3
    h2 --> h3
    c3 --> h3
    w4 --> h3
    h3 --> h4
    h10 --> h4
    h3 --> h5
    h10 --> h5
    h4 --> h6
    h5 --> h6
    f4 --> h6
    h3 --> h7
    h1 --> h8
    f4 --> h8
    h6 --> h9
    h2 --> h10
    c3 --> m1
    c11 --> m1
    d4 --> m1
    w7 --> m2
    c10 --> m3
    a10 --> m4
    p5 --> m5
    p6 --> m5
    h6 --> m6
    classDef crit fill:#fdd,stroke:#c00,stroke-width:2px
    classDef active fill:#def,stroke:#36c,stroke-width:2px
    classDef done fill:#eee,stroke:#999,color:#666
    class c5,a7,a6,a9,a10,m4 crit
    class c4,c6,c15,c7,p2,p5,w3,a1,a5,a2,a3,a11 active
    class f1,f2,f3,f4,c1,c2,c11,c3,d1,d2,d4,p1,p3,w1,w2,w8,w4,w5,w6,w7,w9,a4,h1,h2,h3,h4,h5,h10,m1,m2 done
```

## Milestones

| Milestone | Blocked by | Target date |
|-----------|------------|-------------|
| M1 Core runs in the browser | C3, C11, D4 | 2026-10-25 (done) |
| M2 Web tester live and collecting (reports saved locally and shared as issues) | W7 | 2026-10-25 (done) |
| M6 Test lab running (test modes in the web and desktop apps, first campaign done) | H6 | 2026-11-21 |
| M5 Reports synchronized with the sync server | P5, P6 | 2026-12-11 |
| M3 Library 0.1.0 | C10 | 2027-01-08 |
| M4 Desktop app 0.1.0 | A10 | 2027-01-15 |

## Top risks

| Risk | Impact | Mitigation |
|------|--------|------------|
| Windows virtual controller drivers: ViGEmBus is retired (no longer maintained) and only emulates Xbox 360 and DualShock 4. A custom driver needs kernel/UMDF development plus EV signing and Microsoft attestation. | No DualSense/Switch Pro emulation on Windows in 0.1. | Ship ViGEmBus-based output first (A7); investigate an own VHF/UMDF driver after 0.1 (see "Beyond 0.1"). |
| macOS virtual HID devices require the restricted `com.apple.developer.hid.virtual.device` entitlement (or DriverKit entitlements). | macOS virtual output may be blocked by Apple approval. | Request the entitlement as soon as A9 starts; ship macOS as input/collection-only if not granted. |
| Clone controllers that impersonate genuine VID/PIDs (e.g. a third-party pad in Switch mode reporting as `057e:2009`). | Wrong profile, wrong calibration, failed handshakes. | Fingerprinting beyond VID/PID (C8), community reports. |
| Privacy of collected data (serial numbers, Bluetooth MAC addresses, IPs). | Legal exposure (GDPR), loss of trust. | Reports stay local until their owner shares them (ADR 0007); every reader scrubs or rejects identifiers (P1); explicit consent, retention policy (P3). |
| Few people share reports: sharing needs a GitHub account and a manual step until sync exists (ADR 0007), and browser storage can be dropped (private windows, Safari after seven days without a visit). | Slow data loop after the launch. | One-click copy into a prefilled issue form, downloads for people without an account (W6); sync after M2 (P6). |
| WebAssembly constraints: Gamepad API is poll-only (must be driven from `requestAnimationFrame`), WebHID is Chromium-only, browsers remap pads differently, and embedding profiles grows the `.wasm` bundle. | Web tester behaves differently from native, slow page load. | Browser is an identity dimension in profiles (C2, D1); bundle size budget in CI (W1); WebHID features are opt-in. |
| macOS drives PlayStation pads itself (GameController) and switches them to their extended report, so IOKit HID readers, Chromium's Gamepad API among them, get no input. Reading feature reports over Bluetooth does the same switch on every OS until the pad is power-cycled. | DualSense invisible in Chromium on macOS; other apps losing a pad that we switched. | C15 + W3 read the extended report over WebHID; C6 uses GameController; W3 reads feature reports only after telling the user; the tester tells macOS Chromium users why. |
| Hardware availability for testing many controllers on three OSes. | Profiles verified only on one OS. | The owner's collection and machines (F4), test campaigns (H6, H9) and crowd-sourced reports. |
| Project name: `rustpad` is taken on crates.io and `omnipad` is taken on GitHub, so the project and library are named `anygamepad` (free on crates.io and npm on 2026-10-10). | Someone else takes `anygamepad` before the first release. | Publish placeholder releases early (F1). |
| GitHub Pages only serves static files and does not allow custom HTTP headers (no COOP/COEP, so no `SharedArrayBuffer` or WASM threads; CSP only through a `<meta>` tag). | The sync API needs its own host; some WASM features unavailable. | Keep the web app single-threaded; reports local until sync (ADR 0007); host the API separately with CORS limited to `https://anygamepad.github.io` (P5). |
| Always-on-top widget (A11): Wayland has no standard always-on-top for regular windows, and exclusive full-screen games cover every window on all OSes. | Widget hidden in some setups. | Layer-shell where available, documented fallbacks; recommend borderless windowed mode in games. |
| Multiple providers (native, SDL3, gilrs) opening the same device: duplicates, exclusive-access conflicts, competing handshakes (e.g. two drivers configuring a Switch Pro Controller). SDL3 is also a C dependency (build and cross-compilation complexity). | Duplicate or broken input. | Arbitration layer (C12) lets one provider own each device; SDL hints disable SDL HIDAPI drivers for devices a native driver owns; SDL3 provider is an optional feature. |
| One tester for a large collection: the campaigns (H6, H9) take the owner's time, and a pad that passes on one OS can fail on another. | Slow verification; profiles verified in one environment only. | Quick plan, "Next" suggestions and the coverage matrix (H8) show what is left; H9 is not blocking beyond D3's list; other testers can import an inventory later. |
| Test reports grow large (evidence of every step) or carry personal data in free text (unit labels, notes). | Files too big to keep in the repository; a privacy breach. | Per-step evidence caps and a size budget (H1); the same scrubbing and validation as device reports; the format tells what labels are for. |
| Catalog entries (modes, expected identities) come from manuals and memory until a pad is tested. | Wrong expectations make tests fail for the wrong reason. | Identities may be unknown; a mismatch is a finding, not a failure; H9 corrects the catalog from the reports. |

## Beyond 0.1 (not scheduled yet)

- Own Windows virtual HID driver (VHF/UMDF2) to emulate DualSense and Switch Pro
  Controller; signing and attestation pipeline.
- Second data-loop iteration: use collected reports to extend the curated
  profiles and re-release the library.
- Remapping UI, per-game profiles, macros, gyro-to-mouse/stick in the desktop app.
- Bindings for other languages (C ABI, then C#/Godot/Unity) once the Rust API is
  stable.
- Steam Deck / handheld built-in controller support.
- Test reports from other people (an issue form, then the sync server,
  P6), and the test mode in `germadev/motorust`.

## Files in this roadmap

- [00-foundations.md](00-foundations.md)
- [01-core-library.md](01-core-library.md)
- [02-device-database.md](02-device-database.md)
- [03-collection-pipeline.md](03-collection-pipeline.md)
- [04-web-app.md](04-web-app.md)
- [05-desktop-app.md](05-desktop-app.md)
- [06-hardware-testing.md](06-hardware-testing.md)
