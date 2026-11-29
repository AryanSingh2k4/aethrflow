# Aethr Flow for teams and regulated environments

This is the honest version. It describes what exists in 0.1.0 and what is still
missing before an IT department can sign off. Do not send this to a customer
without reading the last section.

## Why it is procurable at all

Aethr Flow does not process personal data on anyone else's behalf. There is no
account, no cloud, no subprocessor, and no data processor. On the network
question, the product is boring in the way procurement likes:

| Question | Answer |
|---|---|
| Where does audio go? | Nowhere. It is captured, recognised and discarded in RAM on the endpoint. |
| Where does text go? | Into the focused field. Stored optionally in `%APPDATA%\Aethr Flow\history.json`. |
| What leaves the machine? | Only two things, both explicit: a one-time model download you initiate, and an optional update check that is off by default. |
| Do you need a DPA? | There is no data transfer to us, so there is nothing for a DPA to cover. Say this carefully — your legal team decides, not this document. |
| Telemetry? | None. Diagnostics exist only as a "copy diagnostics" button the user presses. |

Because nothing is transmitted, an air-gapped site is a supported configuration
rather than a special case: install, point at a model folder, done.

## Deployment (Windows)

Build the installers:

```bash
npm ci
npm run bundle
# src-tauri/target/release/bundle/nsis/Aethr Flow_0.1.0_x64-setup.exe
# src-tauri/target/release/bundle/msi/Aethr Flow_0.1.0_x64_en-US.msi
```

Silent install:

```powershell
# NSIS — per user, no UI
"Aethr Flow_0.1.0_x64-setup.exe" /S

# MSI — per machine
msiexec /i "Aethr Flow_0.1.0_x64_en-US.msi" /qn /norestart
```

For a fleet, prefer the MSI: it is what SCCM, Intune and GPO `Software
Installation` policies expect.

### Air-gapped sites

1. On a connected machine, run the app once, open **Settings → Models**, and
   press **Download models**. Everything lands in `%APPDATA%\Aethr Flow\models\`.
2. Copy that folder to the target machines:
   `%APPDATA%\Aethr Flow\models\`.
3. Disable the update check (Settings → Privacy) in your baseline image.

The app never re-checks a model it already has, and it will run with the network
interface disabled.

### Pre-seeding configuration

Settings are plain JSON, so a login script or Intune remediation can drop them
in place before first launch:

| File | Purpose |
|---|---|
| `settings.json` | hotkey, activation mode, injection mode, retention |
| `profiles.json` | per-profile formatting rules |
| `apps.json` | per-app profile overrides |
| `terms.json` | organisation vocabulary (product names, client names) |
| `asr.json` | recogniser selection (`sapi`, `sidecar`, `mock`) |
| `clean.json` | optional Tier 1 cleanup sidecar |

`terms.json` is the highest-leverage file for a site: it is what stops "Kubernetes"
becoming "Cooper Netties" in every email.

## Security review answers

- **Binary signing.** Not yet. Ordering an OV/EV certificate is a launch task
  (PLAN §11). Until then, every build is SmartScreen-flagged and most EDR
  products will quarantine it on first run.
- **Unsigned network activity.** Only the model downloader and the update check.
  Both are visible in the app, not hidden behind a service.
- **Elevation.** Aethr deliberately does not request admin. It therefore cannot
  type into elevated windows (Windows blocks it), and it says so instead of
  failing silently.
- **Persistence.** No service, no scheduled task, no driver, no shell extension.
  Two things install: a Start Menu shortcut and an optional Run-key entry
  ("Launch at login") that the user can turn off.
- **Keyboard access.** A global hotkey uses `RegisterHotKey`. Push-to-talk uses a
  low-level keyboard hook, which some EDR products flag; the hook is documented
  in Settings and can be avoided by using toggle mode.
- **Scope of data stored.** Transcripts only, and only if history is enabled.
  Password fields are never typed into and never stored.

## What is still missing for an enterprise sale

Be explicit about these; they are real:

1. **Code signing** — no certificate, so no clean first-run experience.
2. **MSI is unverified on a clean machine** — the build produces one, but it has
   not been smoke-tested across Windows 10/11 SKUs.
3. **No organisation-wide licence enforcement** — `aethr-licence` verifies
   signed offline files; nothing enforces them yet (0.x is free).
4. **No admin console, no fleet visibility** — by design, but buyers ask.
5. **No SOC 2 / ISO 27001 / HIPAA certificate.** We cannot claim these. The
   argument is architectural: there is no service to audit.
6. **Parakeet is not wired.** The shipping recogniser is Windows Speech
   Recognition, which is adequate and noticeably less accurate than the target
   model. For a regulated site dictating medication names or case citations,
   this matters more than for a developer writing commit messages.
