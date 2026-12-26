<p align="center">
  <img src="resources/logo.png" height="64" />
</p>

<h1 align="center">OpenMSLA Core</h1>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPLv3-blue.svg" alt="License: GPLv3"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/language-Rust%202024-orange.svg" alt="Rust 2024"></a>
  <img src="https://img.shields.io/badge/status-prototype-yellow.svg" alt="Status: prototype">
  <img src="https://img.shields.io/endpoint?url=https://ghloc.dev/api/Andcool-Systems/msla-core/badge?filter=.rs$"/>
</p>

OpenMSLA is an open-source control system for DIY MSLA resin 3D printers. It covers the path from slicer output to hardware: parsing jobs, planning layer operations, serving a network API, driving the Z axis and UV light, and displaying status on a local touch screen.

This repository holds the host-side software for the OpenMSLA printer architecture. The daemon runs on a Linux single-board computer and talks to ESP32 firmware for motion and user interface, in the same host-plus-MCU style as Klipper. Unlike Marlin, which is flashed onto a printer mainboard, the core logic here is a Linux service.

This is a working prototype under active development, not a finished product.

<p align="center">
  <img src="resources/main.jpg" width="100%" />
</p>


## Supported hardware

The reference machine is built around these components:

| Role | Reference hardware | Software |
| --- | --- | --- |
| Host controller | Orange Pi 3 LTS (Allwinner H6, 2 GB), Armbian Linux | `msla-daemon` (`aarch64-unknown-linux-gnu`) |
| Motion, UV, fan | Wemos D1 Mini32 (ESP32), TMC2208 Z driver, optical endstop, UV relay | [msla-peripheral](https://github.com/OpenMSLA/msla-peripheral) firmware |
| Local interface | Wemos D1 Mini32 (ESP32), ST7796 TFT, FT6336U touch | [msla-display](https://github.com/OpenMSLA/msla-display) firmware |
| Exposure mask | 7 inch 1024x600 LCD over HDMI / Linux framebuffer | LCD plugin, such as [lcd-sunxi-hdmi-plugin](https://github.com/OpenMSLA/lcd-sunxi-hdmi-plugin) |
| User computer | Windows or Linux | `msla-cli` |

Both ESP32 boards connect to the host over USB-UART at 115200 baud. The printer daemon itself needs Linux: serial ports, `/dev/fb0` or another LCD backend, CPU temperature reading, and the `mount`, `umount`, `findmnt`, and `blkid` tools from the distribution. Windows builds of the daemon exist for development only.

## Architecture

```text
  slicer output (.zip / .photon)
            │ HTTP upload
            ▼
  msla-cli  ──HTTP / UDP──┐
                          ├──► msla-daemon on Linux SBC
  display ESP32 ──UART────┘        ├──UART──► peripheral ESP32 (Z motor, UV, endstop, fan)
                                   ├──plugin──► LCD panel (layer mask)
                                   └──Linux───► USB drive mount / scan
```

The daemon owns all print state. The TFT screen, the CLI, and the REST API are clients; the peripheral ESP32 only executes hardware commands. Layer images never go to the microcontrollers: the daemon writes them to the mask LCD through a plugin.

## Features

- Model input for `.zip` archives (`run.gcode` plus optional `preview.png`) and `.photon` files with RLE-compressed layers. Jobs are converted into a print instruction list that covers Z moves, UV on and off, layer image changes, dwell, homing, stepper control, and forced errors. The daemon reports layer progress and an estimated finish time.
- Network REST API on port 709 for starting prints, pausing, resuming, aborting, homing, moving Z, and reading status or model preview. Pausing switches UV off, lifts the platform clear of the vat, and raises it to the top; resuming returns to the saved height and continues the instruction sequence. LAN discovery on UDP port 710 so the CLI can find printers automatically.
- Cross-platform `msla-cli` for Windows and Linux with print start, status progress bars, abort, pause, resume, homing, move, local model inspection, and installer commands.
- ESP32 display protocol for job status, preview images, USB file browsing and printing, manual bed leveling, homing, and Wi-Fi status.
- USB drive service that scans block devices matching a configurable pattern, mounts them automatically, removes them when unplugged, and exposes their files to the display browser.
- System fan control based on CPU temperature, ramping from off at 40 °C to full speed at 60 °C through the peripheral firmware.
- Dynamic plugin system: LCD output and other features are loaded as shared libraries from the plugins directory, with a versioned ABI and procedural macros for writing new plugins.

A note: the REST API has no authentication and is meant for a trusted local network. Layer images and LCD control depend on a compatible plugin; the daemon will not start without at least one LCD adapter and refuses to run with two.

## Slicer compatibility

The host software reads job files in two formats:

- `.zip` with `run.gcode` and optional `preview.png`, matching the Chitubox export layout. The G-code parser accepts a limited command set: `G0`/`G1` with Z and F, `G21`, `G4`, `G28`, `G90`, `G91`, `M17`, `M18`, `M106`, `M906`, `M6054`, and `M488`. Unknown commands reject the file. Metadata comes from comments such as `volume`, `weight`, `price`, `layerheight`, `totallayer`, and `filename`.
- `.photon` files using the fixed header and layer-table layout accepted by the parser: a 108-byte header, 36-byte layer records, and RLE-compressed layer bitmaps decoded into temporary grayscale PNGs. The sequence uses each layer's exposure and height, bottom lift distance and speed for the bottom layers, regular lift settings, retract speed, and `physical.machine_height` for the final lift. The bottom exposure and off-time fields are read from the file but not applied to the generated sequence, and no format version is checked.

Only `.zip` and `.photon` files are accepted.

## Installation

Prebuilt binaries are published on the GitHub releases page:

- `msla-daemon-aarch64-unknown-linux-gnu` for printer hosts, built from `daemon-v*` tags.
- `msla-cli` for Windows and Linux, built from `cli-v*` tags.

### On the printer

Place `msla-daemon`, a `config.toml`, and the LCD plugin `.so` files on the Linux host. The daemon reads `config.toml` from its working directory and loads plugins from the configured path, for example:

```text
/root/msla/
├── msla-daemon
├── config.toml
└── plugins/
    └── lcd-sunxi-hdmi-plugin.so
```

For the reference Allwinner panel, install `libdrm-tests` so `modetest` is available at `/usr/bin/modetest` and on `PATH`, then switch the panel through DPMS once before printing or let the plugin do it on load.

### Armbian boot configuration

The exposure LCD is driven directly through `/dev/fb0`, so the boot logo, kernel console, and cursor should stay off that screen. Edit `/boot/armbianEnv.txt` (some newer Armbian images keep it at `/boot/firmware/armbianEnv.txt`) and apply these settings:

| Setting | Change | Meaning |
| --- | --- | --- |
| `bootlogo=false` | set to `false` | Stops the Armbian boot logo from being drawn on the LCD |
| `console=serial` | replace `display` or `both` | Routes the kernel and login console to the board UART instead of the screen |
| `disp_mode=1024x600p60` | set to your panel's native mode | Sets the HDMI display mode the boot loader configures |
| `extraargs` | append `vt.global_cursor_default=0 console=ttyS0,115200 video=HDMI-A-1:1024x600@60` | Hides the text cursor, keeps the serial console on `ttyS0` at 115200 baud, and forces the HDMI-A-1 connector to 1024x600 at 60 Hz |
| `verbosity=1` | optional | Reduces kernel log noise on the serial console only |

Replace `1024x600p60` and `1024x600@60` in both places with your panel's native resolution and refresh rate. `HDMI-A-1` is the connector used on the reference Orange Pi board, so change it if your board names the port differently. The plugin writes layer images into `/dev/fb0` from pixel 0 without scaling, so the framebuffer mode must match the layer image resolution.

`extraargs` is one space-separated line. Append the new tokens to whatever is already there rather than replacing the whole line; the reference image also carries `eeprom_en=0` there, which is board-specific and can stay or be removed depending on your board documentation.

Do not copy `overlay_prefix`, `fdtfile`, `rootdev`, `rootfstype`, or `usbstoragequirks` between boards or SD card images. Those describe the specific board, device tree, root filesystem UUID, and USB storage workarounds. In particular, a foreign `rootdev=UUID=...` will stop the system from booting. Leave the values generated by your own Armbian image alone.

The serial console on `ttyS0` needs a 3.3 V USB-UART adapter connected to the board UART at 115200 baud. That port is separate from the USB-UART links to the peripheral and display ESP32 boards.

Setting `console=serial` moves kernel messages off the LCD, but the Armbian login prompt on the first virtual terminal is drawn through the framebuffer console separately. Stop and disable that login service:

```sh
sudo systemctl disable --now getty@tty1.service
```

If your image names the terminal unit differently, find it with `systemctl list-units 'getty@*.service'` and stop the one bound to `tty1`. Leave `serial-getty@ttyS0.service` running if you want a login prompt on the UART console; it does not touch the display. If the screen getty starts again after a reboot, block it with `sudo systemctl mask getty@tty1.service`.

After editing the file, reboot and check the framebuffer:

```sh
ls -l /dev/fb0
cat /sys/class/graphics/fb0/virtual_size
cat /sys/class/graphics/fb0/bits_per_pixel
```

`virtual_size` should report your panel resolution (`1024,600` on the reference panel) and `bits_per_pixel` must be `32` for `lcd-sunxi-hdmi-plugin`, which writes four bytes per pixel.

A minimal systemd unit:

```ini
[Unit]
Description=OpenMSLA 3D Printer Daemon
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
WorkingDirectory=/root/msla
ExecStart=/root/msla/msla-daemon
Restart=on-failure
RestartSec=3
KillSignal=SIGTERM
TimeoutStopSec=10
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=multi-user.target
```

The service usually runs as root because it needs serial port access, USB mount permissions, and LCD device access.

### On the user computer

Run `msla-cli install` to copy the client to `%LOCALAPPDATA%\OpenMSLA\msla-cli.exe` on Windows or `~/.local/bin/msla-cli` on Linux, add it to `PATH`, and optionally add a "Send to printer" context menu entry on Windows. `msla-cli uninstall` removes the installed copy.

## Usage

The CLI finds printers over UDP when `--host` is omitted. Broadcast discovery is the default; `--alt-scan` probes every host on the local subnet instead. `--scan-port` changes the discovery port and `--port` changes the REST port.

```text
msla-cli start <file> [--watch]    upload a model and start printing
msla-cli status [--watch]          show printer state
msla-cli abort                     stop the current print
msla-cli pause                     pause printing
msla-cli resume                    resume printing
msla-cli home                      home the Z axis
msla-cli disable-stepper           disable the Z stepper
msla-cli move-to --pos <mm> [--speed <mm/min>]
msla-cli show-preview              print the preview URL
msla-cli model-info --path <file>  parse a model locally and show metadata
msla-cli change-config [--always-alt-scan true|false] [--default-port N] [--default-scan-port N]
```

REST API endpoints:

| Method | Path | Purpose |
| --- | --- | --- |
| GET | `/status` | Printer state, current operation, progress, and model metadata |
| GET | `/preview` | Preview image of the active job |
| POST | `/start` | Multipart upload of a `.zip` or `.photon` file, limit 100 MB |
| POST | `/abort` | Stop printing |
| POST | `/pause` | Pause an active print |
| POST | `/resume` | Resume a paused print |
| POST | `/home` | Home Z |
| POST | `/disable-stepper` | Disable Z steppers |
| POST | `/move-to` | JSON `{"pos": mm, "speed": mm/min}`, speed 0.5 to 300 |

The daemon answers UDP discovery packets starting with `AA 55 01` with a reply that contains the machine name, daemon version, a hardware id, and the list of supported file extensions.

## Configuration

`config.example.toml` shows the full format:

```toml
[global]
logging_level = "debug"
machine_name = "dev"

[peripheral]
uart = "COM9"
baud_rate = 115200

[rest_api]
addr = "0.0.0.0"
port = 709

[broadcast_listener]
addr = "0.0.0.0"
port = 710

[physical]
machine_height = 185

[control_display]
uart = "COM7"
baud_rate = 115200

[usb_controller]
scan_path = "/dev/disk/by-path"
usb_path_regex = "^.*usb-[^/]+-scsi-0:0:0:0-part[0-9]+$"
mount_point = "/mnt/usb"
scan_period = 1

[plugins]
path = "plugins"
```

`uart` accepts device paths and symlinks. `physical.machine_height` is the top Z position used for the final lift at the end of a print and when the platform is raised during pause or abort, so set it to the actual travel of the machine. The USB regex targets partition entries in `/dev/disk/by-path`; adjust it for another Linux distribution or SBC.

## Plugins

LCD output and other capabilities are plugins, loaded from `[plugins] path`:

- [lcd-sunxi-hdmi-plugin](https://github.com/OpenMSLA/lcd-sunxi-hdmi-plugin) renders layers through the Allwinner HDMI framebuffer.
- [plugin-template](https://github.com/Andcool-Systems/plugin-template) is a starter repository for new plugins.

A plugin is a `.so` or `.dll` exporting `create_plugin_v1` and `plugin_features_v1`. It uses `#[plugin_macro::plugin]` and implements feature traits: `PluginLifecycle` (`main`, required for every plugin) and `PluginLCDAdapter` (`lcd_adapter`). Feature names and symbols are versioned for future ABI changes.

## Building from source

Requires Rust stable with edition 2024 support. The workspace layout is:

- `crates/core` holds shared config, logging, model parsers, print instructions, and types.
- `crates/daemon` builds the printer service binary `msla-daemon`.
- `crates/cli` builds the client binary `msla-cli`.
- `crates/plugin` holds the dynamic plugin host and ABI.
- `crates/plugin/plugin_macro` holds the plugin procedural macros.

Compile and test the workspace on the host:

```sh
cargo build --release
cargo test --workspace
```

Cross-compile the daemon for the reference ARM64 printer with `cargo-zigbuild` (Zig 0.14.1):

```sh
cargo zigbuild --release --target aarch64-unknown-linux-gnu --package msla-daemon --bin msla-daemon
```

Build the user CLI on Windows or Linux:

```sh
cargo build --release --package msla-cli --bin msla-cli
```

GitHub Actions release workflows run on version tags and write the tag version into the built package.

## Contributing

Bug reports and pull requests are welcome through GitHub issues and pull requests. Firmware for the microcontrollers lives in the sibling repositories listed under Supported hardware. Plugin work can start from each plugin repository's own layout or from the plugin template. Test changes with `cargo test --workspace` and keep formatting consistent with `rustfmt.toml`.

## License

Licensed under the GNU General Public License v3.0, see [LICENSE](LICENSE). OpenMSLA is developed by Andcool-Systems.
