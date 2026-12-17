# NBox

Soundboard for Valorant (and any voice chat): plays memes and songs through your mic so your team hears them.

![NBox](docs/screenshot.png)

## Features

- Play sounds into your game mic; your teammates hear them together with your voice
- Global hotkeys per sound (work while the game is focused) + a Stop-all hotkey
- Drag-and-drop import: mp3, wav, ogg, flac, m4a
- Mic noise gate, separate volumes for your voice, your team and your headphones
- VB-Cable is switched **on only while NBox is open**, off when it closes
- No game injection, no memory reading: NBox is just a microphone as far as the game knows

## How it works

NBox mixes your real mic with the sounds and writes the result into **VB-Audio Virtual Cable**.
Valorant uses "CABLE Output" as its mic. NBox never touches the game process.

## Install

1. Download `NBox_x.y.z_x64-setup.exe` from the [Releases](../../releases) page and run it.
2. Approve the Windows admin prompt (needed to install the audio driver).
3. The installer offers to install **VB-Audio Virtual Cable**: click **Yes**. It is downloaded directly
   from [vb-audio.com](https://vb-audio.com/Cable/) and its digital signature is checked before it runs.
4. In Valorant: Settings → Audio → Voice Chat → **Input Device: CABLE Output (VB-Audio Virtual Cable)**.
   Use open mic (voice activation), or hold push-to-talk while a sound plays.

NBox turns the virtual cable **on when it opens and off when it closes**, so it never sits in your
device list while you're not using NBox. Uninstalling NBox removes that and leaves VB-Cable as a normal device.

### About VB-Cable

VB-Audio Virtual Cable is made by [VB-Audio Software](https://vb-audio.com) and is **donationware**:
if you use it, consider supporting its author. NBox does not include or redistribute VB-Cable. The installer
downloads it from VB-Audio's own website, as VB-Audio recommends for apps that need it.

## Develop

```
npm install
npm run tauri dev      # run with hot reload
npm run tauri build    # installer in src-tauri/target/release/bundle/nsis
```

Requires Node.js, Rust (rustup) and Visual Studio C++ Build Tools.

Installer logic lives in `src-tauri/windows/hooks.nsh` and `src-tauri/scripts/*.ps1`.

### Releasing

Bump `version` in `src-tauri/tauri.conf.json` (and `package.json`), then:

```
git tag v0.1.0
git push origin v0.1.0
```

GitHub Actions (`.github/workflows/release.yml`) builds the installer and creates a **draft release**
with it attached. Review it on GitHub and click *Publish*.

## Layout

- `src-tauri/src/audio/engine.rs`: real-time engine (cpal/WASAPI): mic → gate → mix → cable, plus headphone monitor
- `src-tauri/src/audio/decoder.rs`: symphonia decoding into RAM
- `src-tauri/src/main.rs`: Tauri commands and global hotkeys
- `src-tauri/src/library.rs`: library/settings in `%APPDATA%\com.nbox.soundboard\library.json`
- `src/`: React + Tailwind UI (black/orange pixel theme)
