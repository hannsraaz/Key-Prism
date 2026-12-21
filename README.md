<h1 align="center">KeyPrism</h1>

<p align="center">Full-keyboard RGB lighting for the Acer Aspire 7 A715-79G.<br>
Preview effects, tune colors, and keep your lighting running from the Windows tray.</p>

<p align="center">
  <a href="https://github.com/hannsraaz/Key-Prism/releases/latest/download/KeyPrism-Setup-x64.exe"><img src="docs/download.svg" alt="Download the latest KeyPrism installer for Windows x64" width="298"></a><br>
  <a href="https://github.com/hannsraaz/Key-Prism/releases/latest">Release notes and SHA-256</a> · <a href="#install-on-windows">Installation instructions</a>
</p>

![Reactive typing with a blue idle color, white flash and adjustable fade time](docs/screenshots/typing.png)

| Rainbow | Settings |
| :---: | :---: |
| [![Rainbow preview with cycle duration and saturation controls](docs/screenshots/rainbow.png)](docs/screenshots/rainbow.png) | [![Settings for gamma, startup and reduced motion](docs/screenshots/settings.png)](docs/screenshots/settings.png) |

## Lighting effects

| Effect | Description |
| --- | --- |
| Solid color | Pick a color from the palette or enter a hex value. |
| Rainbow | Smooth, full-keyboard transitions through the color spectrum. |
| Breathing | Gradual fade-in and fade-out lighting. |
| Music Sync | Lighting that reacts to audio activity. |
| Reactive Typing | Full-keyboard flashes in response to keystrokes. |

## Hardware compatibility

| Component | Target |
| --- | --- |
| Laptop | Acer Aspire 7 A715-79G |
| Operating system | Windows |
| Build | Native Rust for Windows x64 |
| Lighting interface | Acer/Insyde vendor interface (`InsydeDCHU.dll`) |

Other Acer models may use different lighting controllers and are not guaranteed to work.

## How it works

KeyPrism generates RGB color values for lighting effects and sends them to the keyboard through the compatible vendor lighting interface. This approach avoids direct BIOS or embedded-controller modifications.

## Install on Windows

When upgrading from 0.4.0, use **Quit** on each KeyPrism tray icon before running setup.
[Download the latest installer](https://github.com/hannsraaz/Key-Prism/releases/latest/download/KeyPrism-Setup-x64.exe), run it, and open KeyPrism from the Start menu.
Setup installs for the current user and offers an optional desktop shortcut.
The installer is unsigned and does not include Acer drivers or the vendor DLL.

1. Select an effect and choose **Run preview** to see it on the onscreen keyboard.
2. With the original Acer drivers installed, select **Keyboard** and **Apply to keys** to control the backlight. If automatic detection fails, place the laptop's original `InsydeDCHU.dll` in a `vendor` folder beside `KeyPrism.exe`.
3. Choose **Save** to keep your settings, including the optional Windows sign-in preference. Settings are stored in `%APPDATA%\AcerRGB-SingleZone\settings.json`.

**Stop** fades to black. Closing the window keeps the app running when the tray is available.
Launch KeyPrism again or choose **Open KeyPrism** in the tray to return to the
same window without restarting your effect.
Use **Quit KeyPrism** in Settings to exit. The vendor interface cannot reliably restore
the previous lighting, so quitting can leave the last color on.

To uninstall, quit KeyPrism and remove it from Windows **Installed apps**.
Your saved settings remain available for reinstall.

## Build from source

Clone the repository:

```bash
git clone https://github.com/hannsraaz/Key-Prism.git
cd Key-Prism
```

### Rust app

Install Rust through rustup and put 64-bit MinGW binutils on PATH. The project
selects the stable Windows GNU toolchain. The PowerShell helper also looks in
`target\w64devkit\bin` and uses Rust's bundled linker libraries.

```powershell
.\cargo-rgb.ps1 build --locked --release
.\target\release\acer-rgb-single-zone.exe
```

**Run Preview.bat** and **Run Rust Preview.bat** also open the preview.
Preview skips the lighting DLL. Music uses WASAPI playback loopback and typing
uses key-down notifications without reading characters.

### Build the installer

Install Inno Setup 6 and run the packaging script from the repository root.
Omit `-Compiler` if `ISCC.exe` is on PATH.

```powershell
.\installer\build.ps1 -Compiler 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe'
```

The script builds the release executable and writes the versioned installer to `dist`.
For each GitHub release, upload the same installer as `KeyPrism-Setup-x64.exe` so the download button follows the latest release.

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
