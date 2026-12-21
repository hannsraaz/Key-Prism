# KeyPrism

**Your keyboard. Your colors. Your rhythm.**

![Platform](https://img.shields.io/badge/Platform-Windows-blue)
![Language](https://img.shields.io/badge/Language-Rust%20%2B%20Python-orange)
![Hardware](https://img.shields.io/badge/Hardware-Acer%20Aspire%207-green)

KeyPrism is a lightweight RGB keyboard lighting controller designed for the Acer Aspire 7. It aims to bring dynamic lighting effects to compatible laptop keyboards through the existing vendor lighting interface, without requiring custom firmware or BIOS modifications.

## Features

The project focuses on four lighting modes:

| Effect | Description |
| --- | --- |
| Rainbow | Smooth, full-keyboard transitions through the color spectrum. |
| Breathing | Gradual fade-in and fade-out lighting. |
| Music Sync | Lighting that reacts to audio activity. |
| Reactive Typing | Full-keyboard flashes in response to keystrokes. |

## Hardware compatibility

| Component | Target |
| --- | --- |
| Laptop | Acer Aspire 7 A715-79G |
| Operating system | Windows |
| Build | Native Rust for Windows x64, or Python 3.11 (64-bit) |
| Lighting interface | Acer/Insyde vendor interface (`InsydeDCHU.dll`) |

Other Acer models may use different lighting controllers and are not guaranteed to work.

## How it works

KeyPrism generates RGB color values for lighting effects and sends them to the keyboard through the compatible vendor lighting interface. This approach avoids direct BIOS or embedded-controller modifications.

## Getting started

Clone the repository:

```bash
git clone https://github.com/hannsraaz/Acer-backlit-animation.git
cd Acer-backlit-animation
```

### Rust app

Install Rust through rustup and put 64-bit MinGW binutils on PATH. The project
selects the stable Windows GNU toolchain. The PowerShell helper also looks in
`target\w64devkit\bin` and uses Rust's bundled linker libraries.

```powershell
.\cargo-rgb.ps1 build --locked --release
.\target\release\acer-rgb-single-zone.exe
```

The executable runs without Python. **Run Rust Preview.bat** also opens the
preview. Select an effect and press **Start / Apply** to see the color strip.
Preview skips the lighting DLL. Music uses WASAPI playback loopback and typing
uses key-down notifications without reading characters.

For physical lighting, use the laptop's original drivers and place its
`InsydeDCHU.dll` in the repository's `vendor` folder or in a `vendor` folder
beside the executable. The DLL is excluded from Git. Launch
`.\target\release\acer-rgb-single-zone.exe --live` and press **Start / Apply**.
**Stop** fades to black. Closing the window hides it in the tray when available.
Choose **Quit** to exit. The interface cannot reliably restore the full
pre-launch color, so quitting can leave the last color in place.

**Save settings** persists the controls and applies the optional Windows
sign-in checkbox. Both versions share the settings file and startup entry.

### Rust validation

All four effects were physically tested on one Acer Aspire 7 A715-79G with
the scheduler capped at 10 FPS. The tester confirmed smooth transitions and
typing response. The successful runs reported zero failed color transactions.
Higher rates have only been benchmarked in software.

```powershell
.\cargo-rgb.ps1 test --locked
.\cargo-rgb.ps1 test --locked benchmark_preview -- --ignored --nocapture
Start-Process .\target\release\acer-rgb-single-zone.exe -ArgumentList '--smoke' -Wait -PassThru
```

The GUI smoke test forces preview mode, checks the tray and playback loopback,
simulates typing flashes and verifies the fade to black. It requires a Windows
desktop and playback endpoint. Exit code zero indicates success.

### Python version

```powershell
python -m venv .venv
.\.venv\Scripts\python.exe -m pip install -e .
.\.venv\Scripts\python.exe launch.py
```

The original **Run Preview.bat**, **Run Lighting.bat** and JSON test reports
belong to the Python implementation.

## Limitations

- Per-key RGB effects are not supported by the target lighting interface.
- Reactive typing is intended to affect the full keyboard rather than individual keys.
- Brightness can be simulated by scaling RGB values where native brightness control is unavailable.
- Compatibility outside the target laptop model has not been established.

## Contributing

Bug reports, compatibility feedback, performance improvements, and new lighting effect ideas are welcome. When reporting hardware issues, include your laptop model and Windows version.

## Disclaimer

KeyPrism is an independent project and is not affiliated with Acer, Insyde Software, or OpenRGB. Use only on compatible hardware. Vendor drivers and libraries remain subject to their respective licenses.

## License

See the repository's LICENSE file, if provided, for applicable terms.

---

Built for laptop enthusiasts who want more control over their RGB lighting.
