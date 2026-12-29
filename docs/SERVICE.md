# V-Control Service & Watchdog (`VControlSvc` / `VControlWatchdog`)

This document describes the privileged backend (`vcontrol-service`), the independent thermal failsafe watchdog (`vcontrol-watchdog`), their security boundaries, the HP BIOS WMI (`hpqBIntM`) protocol reference with provenance citations, the interactive verification flow, and the scripting CLI & IPC contracts for `vcontrol-ui`.

---

## 1. Windows Services, Installation & CLI

| Service Name | Binary | Account | Start Type |
|---|---|---|---|
| `VControlSvc` | `%ProgramFiles%\V-Control\vcontrol-service.exe` | `LocalSystem` | Automatic |
| `VControlWatchdog` | `%ProgramFiles%\V-Control\vcontrol-watchdog.exe` | `LocalSystem` | Automatic |

- **Non-user-writable installation:** `vcontrol-service install` validates that the target directory is under `%ProgramFiles%` (`C:\Program Files\V-Control`), copies both `vcontrol-service.exe` and `vcontrol-watchdog.exe` there, creates and locks `%ProgramData%\V-Control` with an admin-only protected DACL (`D:P(A;OICI;GA;;;SY)(A;OICI;GA;;;BA)`), and registers both `VControlSvc` and `VControlWatchdog` independently in SCM with automatic restart failure actions.
- **Admin / Service subcommands (`vcontrol-service`):**
  - `vcontrol-service install` — Install/update `VControlSvc` and `VControlWatchdog` under `%ProgramFiles%\V-Control`.
  - `vcontrol-service uninstall` — Stop and remove both services from SCM.
  - `vcontrol-service verify` — **Elevated interactive verification**: tests each hardware `Feature` (`Thermal`, `Fan`, `GpuPower`, `Keyboard`, `Mux`) one at a time on the current `(board_id, bios_version)`, checks RPM read-back, always restores prior state / BIOS Auto, asks for user confirmation, and writes verified features to `%ProgramData%\V-Control\verified.json`.
  - `vcontrol-service run-console` — Run in the foreground for development (Ctrl-C triggers clean shutdown and BIOS Auto handback if needed).
  - `vcontrol-service --probe` — Emit a strictly read-only hardware/WMI/NVML/HP-service JSON report to stdout (including full raw replies of `0x2D`, `0x2F`, `0x28`, `0x23`, driverless thermal zones, and read-only capability queries when elevated). Contains **no personal data** (no serial number, user name, or host name).
  - `vcontrol-service` (no args) — Entry point invoked by Windows Service Control Manager.
- **Unprivileged Scripting CLI client (`vcontrol-service`, talks to `\\.\pipe\vcontrol-ipc`):**
  - `vcontrol-service status [--json]` — Prints current status or raw `Status` JSON.
  - `vcontrol-service set-fans auto | max | <rpm> | <rpm0> <rpm1> | curve <T:RPM,T:RPM,...> [<T:RPM,...>]` — Sends `Request::SetFans`.
  - `vcontrol-service profile <auto|performance|max> | --file <path.json> | --json '<json>'` — Sends `Request::ApplyProfile`.
  - `vcontrol-service set-gpu-power <base|extra|boost>` — Sends `Request::SetGpuPower`.
  - `vcontrol-service set-mux <hybrid|discrete>` — Sends `Request::SetMuxMode` (prints reboot-required notice on success).
  - `vcontrol-service set-keyboard <on|off> [RRGGBB ...]` — Sends `Request::SetKeyboard`.
  - The CLI verifies that the named pipe is owned by `LocalSystem` or `BUILTIN\Administrators` before transmitting any request.

---

## 2. Named Pipe IPC (`vcontrol-ui` / CLI <-> `vcontrol-service`)

- **Pipe Name:** `\\.\pipe\vcontrol-ipc` (`vcontrol_core::protocol::PIPE_NAME`)
- **Framing:** Newline-delimited UTF-8 JSON (`Request\n` -> `Response\n`) matching `vcontrol_core::protocol::{Request, Response}`.
- **Request Limit:** Strict maximum of `8192` bytes per line (`protocol::MAX_REQUEST_BYTES`). Oversized lines receive `Response::Error { code: BadRequest, .. }` and the server disconnects the client.
- **Supported Commands (`Request`):**
  - Read-only: `GetStatus`, `RunProbe`
  - Thermal / Fan: `SetThermalMode`, `RestoreAuto`, `SetFans` (`Auto` / `Max` / `Manual { rpm }` / `Curve { points }`)
  - Hardware extras: `SetGpuPower`, `SetKeyboard`, `SetMuxMode` (takes effect after reboot), `ApplyProfile`
  - UnbloatHP: `SetHpServiceState`, `RollbackAllServices`
  - There is **no raw WMI passthrough**.
- **Hardening:**
  - `FILE_FLAG_FIRST_PIPE_INSTANCE` with `nMaxInstances = 1` prevents pipe squatting.
  - `PIPE_REJECT_REMOTE_CLIENTS` blocks SMB/remote access at the kernel level.
  - **SDDL DACL:** `D:(D;;GA;;;NU)(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)`
    - Network (`NU`): Denied all access.
    - LocalSystem (`SY`) & Administrators (`BA`): Full Control.
    - Interactive Users (`IU`): Read/Write (`GENERIC_READ | GENERIC_WRITE`).

---

## 3. OMEN Key UI Notification (`Global\VControlOmenKeyEvent`)

Because `VControlSvc` runs in Session 0 (`LocalSystem`), it listens to `root\wmi` WQL event notifications:

```sql
SELECT * FROM hpqBEvnt WHERE EventID = 29 AND EventData = 8613
```

and signals a cross-session named Windows Event:

- **Exact Kernel Object Name:** `Global\VControlOmenKeyEvent`
- **Object Type:** Auto-reset Win32 Event (`bManualReset = FALSE`, `bInitialState = FALSE`)
- **Debounce:** 350 ms in the service
- **SDDL DACL:** `D:(D;;GA;;;NU)(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x00100000;;;IU)` (`IU` gets `SYNCHRONIZE` only).

---

## 4. Per-Feature Hardware Verification (`verified.json` & `boards/*.json`)

Instead of a permanent blanket read-only lock, hardware writes are gated **per `Feature`** (`Thermal`, `Fan`, `GpuPower`, `Keyboard`, `Mux`) for the exact live `(board_id, bios_version)` pair read directly from `Win32_BaseBoard.Product` and `Win32_BIOS.SMBIOSBIOSVersion`:

1. **Compiled-in allow-list (`boards/*.json`):** Embedded into `vcontrol-core` at compile time (`verified_bios_versions` + `verified_features`).
2. **Admin-only local verification (`%ProgramData%\V-Control\verified.json`):** Written atomically by `vcontrol-service verify` inside the admin-only `%ProgramData%\V-Control` directory (`D:P(A;OICI;GA;;;SY)(A;OICI;GA;;;BA)`).
3. **BIOS Update Invalidation:** `vcontrol_core::board::effective_features` only accepts a `verified.json` record when `record.board_id` matches (case-insensitive) AND `record.bios_version` matches **exactly**. After any BIOS update, writes automatically lock back to read-only until the user re-runs `vcontrol-service verify`.
4. **Profile Persistence (`%ProgramData%\V-Control\last-profile.json`):** `ApplyProfile` saves the last applied `Profile` tagged with `(board_id, bios_version)`. On service startup (boot) and `PowerEventParam::ResumeAutomatic` / `ResumeSuspend`, the service reapplies it **only** if `(board_id, bios_version)` matches, the fan setting passes validation, and every feature required by the profile is verified; any failure triggers a safe Auto handback.

---

## 5. Manual Fan Control, Temperature Curves, Safety & Watchdog

- **Strict `0x2E` (`SetFanLevel`) Rules:**
  - Supersedes the v0.1.0 blanket ban on `0x2E`: `0x2E` may be sent **only** by `vcontrol-service` when `Feature::Fan` is verified, with per-fan values strictly inside `control::MIN_MANUAL_RPM..=MAX_MANUAL_RPM` (`2000..=6100` RPM), further clamped by the BIOS fan table (`0x2F`) when valid.
  - **Zero RPM (`0`) is NEVER written** — enforced at `FanSetting::validate()`, `ThermalController`, AND inside `WmiWorker::validate_0x2e_payload()` before `ExecMethod`.
  - `vcontrol-watchdog` still **unconditionally forbids `0x2E`**.
- **Safe 3-Step Auto Handback (`Max` / `Manual` / `Curve` -> `Auto`):**
  1. Disable Max Fan (`0x27` `{0, 0, 0, 0}`).
  2. Wait `250 ms` (`HANDBACK_SETTLE_DELAY`) for airflow settling.
  3. Restore BIOS automatic fan control (`0x1A` `{0xFF, 0x30, 0x01, 0x00}` for Thermal Policy V1, or `{0x01, 0x00, 0x00, 0x00}` for V0).
- **Per-Fan Temperature Curves:**
  - Driven by `max(cpu_temp_c, gpu_temp_c)` (linearly interpolated per fan between curve points, evaluated every 2 seconds with 100 RPM hysteresis).
- **Temperature Override with Hysteresis:**
  - While in `Manual` or `Curve` mode, if `cpu_temp_c >= 90 °C` (`CPU_OVERRIDE_C`) OR `gpu_temp_c >= 84 °C` (`GPU_OVERRIDE_C`), the controller sets `thermal_override = true` and forces Max Fan (`0x27 {1}`).
  - Hysteresis (`5 °C`): override stays active until all available sensors cool to `cpu <= 85 °C` AND `gpu <= 79 °C`, then releases `0x27 {0}`, waits 250 ms, and restores the configured Manual/Curve RPM.
- **Lost Sensor, Fan Stall & Error Failsafes:**
  - **Lost sensor:** If neither CPU nor GPU temperature is available for 3 consecutive ticks while in `Manual` or `Curve` mode (or immediately when attempting to enter `Curve` mode with no sensors), the controller executes the 3-step Auto handback.
  - **RPM read-back & fan stall:** After every `0x2E` write (300 ms sanity check) and continuously in the 1-second background loop, `0x2D` is checked. Any 0-RPM stall (immediate on write, or 2 consecutive ticks in background) forces 3-step Auto handback. If RPM drifts >600 RPM from target after 6 seconds (mitigating known firmware override drops), `0x2E` is re-asserted once; any write error triggers immediate 3-step Auto handback.
  - **EC Keep-Alive:** Re-asserts active `Manual` (`0x2E`), `Curve` (`0x2E`), `Max` (`0x27 {1}`), or `Performance` (`0x1A`) every 45 seconds against the 120-second HP EC watchdog.
  - **Fail safe on every error path:** Any WMI write failure while in `Max`, `Manual`, `Curve`, or `Performance` invokes best-effort 3-step Auto handback.
- **Sleep / Resume / Shutdown:**
  - `Stop`, `Shutdown`, `Preshutdown`, and `PowerEventParam::Suspend` execute 3-step Auto handback whenever any thermal or fan override is active.
  - `ResumeAutomatic` and `ResumeSuspend` synchronize Auto and then safely reapply `%ProgramData%\V-Control\last-profile.json` if verified.
- **Independent Watchdog (`VControlWatchdog`):**
  - `VControlSvc` atomically writes `%ProgramData%\V-Control\heartbeat` once per second:
    ```json
    {
      "pid": 1234,
      "unix_ms": 1735430400000,
      "board_id": "8BD4",
      "bios_version": "F.32",
      "mode_changed": true,
      "current_mode": "Auto",
      "fan_override_active": true,
      "fan_setting": { "Manual": { "rpm": [3500, 3500] } }
    }
    ```
  - `VControlWatchdog` reads `Win32_BaseBoard.Product` and `Win32_BIOS.SMBIOSBIOSVersion` directly from WMI, checks `boards/*.json` + `%ProgramData%\V-Control\verified.json` for `Feature::Thermal` or `Feature::Fan`, and polls every 2 seconds.
  - If the heartbeat is stale (>10 s) while `fan_override_active` is true, `fan_setting != Auto`, or `mode_changed && current_mode != Auto`, it executes the 3-step BIOS Auto handback once per stale episode (never sending `0x2E`).

---

## 6. HP BIOS WMI Protocol Reference & Citations

All hardware calls go strictly through `root\wmi:hpqBIntM` (`hpqBIOSInt128`, `hpqBDataIn` with `Sign = "SECU"`). **No direct EC I/O, no kernel driver, and no undervolt are used.**

Protocol specifications below were referenced from public community documentation (**OmenMon** GPL-3.0 protocol docs, Linux kernel **`drivers/platform/x86/hp/hp-wmi.c`**, **OmenCore**, and **`omen-rs`** — protocol specification only, clean-room MIT implementation).

| Command | Opcode (`CommandType`) | Access | Payload / Reply Layout | Protocol Source | Status on `8BD4` (`F.32`) |
|---|---|---|---|---|---|
| `0x20008` | `0x10` (`GetFanCount`) | Read | Reply byte `[0]` = fan count; also pre-queried before `0x2E` on some 2023+ boards | OmenMon / OmenCore / `hp-wmi.c` | **Unconfirmed** (run elevated `--probe`) |
| `0x20008` | `0x1A` (`SetThermalPolicy`) | Write (`Thermal`) | 4 bytes `{0xFF, policy, byBios, 0x00}`; V1 (`0x28[3] >= 1`): `0x30`=Auto/Balanced, `0x31`=Performance, `0x50`=Cool; V0: `0x00`/`0x01`; BIOS Auto handback sets `byBios=0x01` (V1) or `{0x01,0,0,0}` (V0) | OmenMon / Linux `hp-wmi.c` / `omen-rs` | **Unconfirmed** (requires `verify`) |
| `0x20008` | `0x21` (`GetGpuPower`) | Read | 4-byte reply `[cTGP, PPAB, dState, peakTempC]` | OmenMon / OmenCore / `omen-rs` / `hp-wmi.c` | **Unconfirmed** (run elevated `--probe`) |
| `0x20008` | `0x22` (`SetGpuPower`) | Write (`GpuPower`) | 4 bytes `[cTGP, PPAB, dState=1, peakTempC]` (`Base=[0,0,1,peak]`, `Extra=[1,0,1,peak]`, `Boost=[1,1,1,peak]`; default `peakTempC=0x57` / 87 °C, never 0) | OmenMon / OmenCore / `omen-rs` / `hp-wmi.c` | **Unconfirmed** (requires `verify`) |
| `0x20008` | `0x23` (`GetTemp`) | Read | 4-byte reply; byte `[0]` = temperature in °C (chassis/BIOS thermal sensor) | OmenMon / `hp-wmi.c` | **Unconfirmed** (run elevated `--probe`; ACPI fallback implemented) |
| `0x20008` | `0x27` (`SetMaxFan`) | Write (`Thermal` / `Fan`) | 4 bytes `[enabled (0/1), 0, 0, 0]` | OmenMon / `hp-wmi.c` / `omen-rs` | **Unconfirmed** (requires `verify`) |
| `0x20008` | `0x28` (`GetSystemDesignData`) | Read | 128-byte reply: `[3]` = thermal policy version (`0`=V0, `1`=V1), `[4] & 1` = software fan control flag | OmenMon / `hp-wmi.c` | **Unconfirmed** (run elevated `--probe`) |
| `0x20008` | `0x2D` (`GetFanLevel`) | Read | Bytes `[0..2]` = current fan speeds in hundreds of RPM (`val * 100`) | OmenMon / `hp-wmi.c` / `omen-rs` | **Unconfirmed** (run elevated `--probe`) |
| `0x20008` | `0x2E` (`SetFanLevel`) | Write (`Fan`) | 4 bytes `[fan0_hundreds, fan1_hundreds, 0, 0]`; strictly `20..=61` (`2000..=6100` RPM), clamped by `0x2F`, **never 0** | OmenMon / OmenCore / `hp-wmi.c` / `omen-rs` | **Unconfirmed** (requires `verify`) |
| `0x20008` | `0x2F` (`GetFanTable`) | Read | 128-byte reply: header count + triplets `(fan0_level, fan1_level, step/noise)` in hundreds of RPM; parsed defensively with fallback to `2000..=6100` | OmenMon / OmenCore / `hp-wmi.c` | **Unconfirmed** (run elevated `--probe`) |
| `0x00001` / `0x20008` | `0x52` (`GetGpuMode` / MUX) | Read | Byte `[0] & 0x7F`: `0x00`/`0x02`=Hybrid, `0x01`=Discrete | OmenMon / Linux `hp-wmi` MUX patches | **Unconfirmed** (run elevated `--probe`) |
| `0x00002` | `0x52` (`SetGpuMode` / MUX) | Write (`Mux`) | 4 bytes `[mode (0=Hybrid, 1=Discrete), 0, 0, 0]`; `rwReturnCode = 0` or `6` (pending reboot) | OmenMon / Linux `hp-wmi` MUX patches | **Unconfirmed** (requires `verify`; reboot required) |
| `0x20009` | `0x01` (`KbdGetType`) | Read | Keyboard lighting capability query | OmenMon / Linux `hp-wmi` fourzone patches | **Unconfirmed** (run elevated `--probe`) |
| `0x20009` | `0x02` / `0x03` (`KbdColorTable`) | Read / Write (`Keyboard`) | 128-byte buffer; 4 RGB zones (12 bytes) at offset `25..37`; service uses read-modify-write to preserve bytes `0..25` and `37..128` | OmenMon / Linux `hp-wmi` fourzone patches | **Unconfirmed** (requires `verify`) |
| `0x20009` | `0x04` / `0x05` (`KbdBacklight`) | Read / Write (`Keyboard`) | Byte `[0]`: `0xE4` (bit 7 set) = ON, `0x64` = OFF | OmenMon / Linux `hp-wmi` fourzone patches | **Unconfirmed** (requires `verify`) |

### Driverless CPU Temperature Sources (Fallback Chain)
1. **HP BIOS WMI `0x23`** (`root\wmi:hpqBIntM`, `Command = 0x20008, CommandType = 0x23`, byte `[0]` in `1..=120 °C`). Note: on some HP models `0x23` reports chassis/IR or EC thermal sensor rather than CPU die package temperature; `--probe` reports all sources side-by-side.
2. **`root\wmi:MSAcpi_ThermalZoneTemperature`** (`CurrentTemperature / 10 - 273`, highest valid zone in `1..=120 °C`).
3. **`root\cimv2:Win32_PerfFormattedData_Counters_ThermalZoneInformation`** (`Temperature - 273`, highest valid zone in `1..=120 °C`).

---

## 7. UnbloatHP Service Manager & NVML Telemetry

- **UnbloatHP:** Strictly whitelisted to `vcontrol_core::catalog::HP_SERVICES`. Two-factor verification requires canonicalized path under `%SystemRoot%\System32\DriverStore\FileRepository\hp*.exe` AND valid Authenticode (embedded or WHQL catalog). Atomic snapshot at `%ProgramData%\V-Control\services.snapshot.json` is treated as untrusted on read.
- **NVML:** `nvml.dll` loaded strictly via `LOAD_LIBRARY_SEARCH_SYSTEM32`, cached for 5 seconds, and polled in the background **only** while a non-Auto fan override (`Manual`/`Curve`/`Max`) is active so idle Auto mode avoids waking a sleeping Optimus dGPU.
