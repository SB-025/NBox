<div align="center">

<img src="docs/logo.png" width="96" alt="NBox logo" />

# NBox

**A soundboard for Valorant and any voice chat. Play memes, sound effects and songs through your mic so your whole team hears them.**

![Platform](https://img.shields.io/badge/platform-Windows%2011%20%7C%2010-ff7a00?style=flat-square)
![Built with Tauri](https://img.shields.io/badge/built%20with-Tauri%202-ff7a00?style=flat-square)
![Rust](https://img.shields.io/badge/audio-Rust-ff7a00?style=flat-square)
![License: MIT](https://img.shields.io/badge/license-MIT-ff7a00?style=flat-square)

<a href="https://github.com/SB-025/NBox/releases/latest/download/NBox-Setup.exe"><img src="https://img.shields.io/badge/%E2%AC%87%20Download%20for%20Windows-NBox--Setup.exe-ff7a00?style=for-the-badge" alt="Download NBox for Windows" /></a>

[Install guide](#-installation) · [How it works](#%EF%B8%8F-how-it-works) · [Usage](#-using-nbox) · [Troubleshooting](#-troubleshooting) · [Build from source](#%EF%B8%8F-building-from-source)

![NBox screenshot](docs/screenshot.png)

</div>

---

## ✨ Features

- **Sounds go straight into your game mic.** Teammates hear your sounds *and* your voice at the same time.
- **Share your music.** Send Spotify, YT Music or any other app's sound to your team, with its own volume.
- **Global hotkeys.** Give every sound its own key. Hotkeys work while the game is focused, no alt-tabbing.
- **Stop-all hotkey.** Kill every playing sound instantly (default `Ctrl + Alt + Backspace`).
- **Drag & drop.** Drop `mp3`, `wav`, `ogg`, `flac` or `m4a` files onto the window to add them.
- **Full mixer.** Separate volumes for your voice, for what your team hears, and for your own headphones.
- **Noise gate.** Keeps keyboard and background noise out of voice chat when you're not talking.
- **Live level meters.** See your mic level and exactly what is being sent to the game.
- **Smart virtual cable.** NBox switches VB-Audio Virtual Cable **on only while it's open** and off the moment you close it, so your device list stays clean.
- **One-click installer.** Sets everything up, including the virtual cable driver.
- **Lightweight.** ~3 MB installer, low CPU and RAM use, so it's comfortable to leave running while you game.
- **No game hooking.** NBox never touches the game process; to the game it's just a microphone.

---

## 📥 Installation

### Requirements
- Windows 11 or an up-to-date Windows 10, 64-bit (developed and tested on Windows 11)
- An internet connection during install (to download VB-Audio Virtual Cable)

### Steps
1. **[Download NBox-Setup.exe](https://github.com/SB-025/NBox/releases/latest/download/NBox-Setup.exe)**. It always downloads the latest version.
   *(Older versions are on the [Releases](https://github.com/SB-025/NBox/releases) page.)*
2. Run it. If Windows SmartScreen says *"Windows protected your PC"*, click **More info → Run anyway**.
   *(This appears because NBox isn't code-signed yet. It's normal for new open-source apps.)*
3. Click **Yes** on the admin prompt. Admin rights are needed to install the audio driver.
4. When asked **"Download and install VB-Audio Virtual Cable now?"**, click **Yes**.
   It's downloaded directly from [vb-audio.com](https://vb-audio.com/Cable/), and its digital signature
   is verified before it runs.
5. Done. Open **NBox** from the Start menu.

> If VB-Cable is already installed, the installer detects it and skips that step.

---

## 🎮 Game setup

### Valorant
1. Open **NBox** first. The status badge at the top should show **■ LIVE**.
2. In Valorant open **Settings → Audio → Voice Chat**.
3. Set **Input Device** to **`CABLE Output (VB-Audio Virtual Cable)`**.
4. Turn on **Party Voice** / **Team Voice**.
5. Use **open mic** (voice activation), *or* hold your push-to-talk key while a sound plays.
6. If the start of sounds gets cut off, lower the **Mic Sensitivity Threshold**.

### Discord, CS2, Apex, Fortnite, OBS, any other app
Same idea: choose **`CABLE Output (VB-Audio Virtual Cable)`** as your **microphone / input device**
in that app's voice settings.

> Your real microphone is still used. NBox mixes it with the sounds, so there is nothing else to change.

---

## 🔊 Using NBox

### Adding sounds
- Drag audio files onto the window, or click **+ ADD**.
- Supported: `mp3`, `wav`, `ogg`, `flac`, `m4a`/`aac`.
- Files are copied into NBox's library, so you can delete or move the originals afterwards.

### Playing sounds
- **Click** a tile to play it. Click again to restart it.
- Hover a tile and click **STOP** to stop just that sound, or **STOP ALL** to stop everything.

### Hotkeys
1. Hover a sound and click **EDIT**.
2. Click the **Hotkey** box and press a key or combo (for example `Numpad 1`, `Ctrl + F1`).
3. Click **SAVE**.

Tips:
- Use keys the game doesn't need. **Numpad keys** are perfect.
- NBox reserves a hotkey system-wide, so the game won't receive that key while NBox is running.
- **Backspace** in the hotkey box clears it; **Esc** cancels.

### The mixer (right panel)

| Control | What it does |
|---|---|
| **Send my voice** | Turn your real mic on/off in the game (sounds still play). |
| **Mic volume** | How loud your voice is in the game. |
| **Noise gate** | Mutes your mic below a level. Raise it until the meter turns grey while you're silent. The white mark is the threshold. |
| **Volume teammates hear** | Master volume of the sounds that go into the game. |
| **Play in my headphones** | Hear the sounds yourself too. |
| **Headphone volume** | How loud *you* hear them; doesn't affect your team. |
| **Stop-all hotkey** | Global key to stop every sound. |
| **Devices** | Pick your microphone, the virtual cable and your headphones. *Auto* works for most setups. |

### Sharing music (Spotify, YT Music, ...)
1. Start playing music in Spotify, or YT Music in a browser.
2. In the **Music** bar below your sounds, click the app's logo and turn on **Send to game**.
3. Set **Music volume** so your team can still hear you.

- Only the app you pick is sent. You keep hearing it normally; no login or Premium is needed.
- With a browser, **everything it plays is sent**, not just one tab. Use a separate browser for music.
- Muting the app itself, or turning it down, also changes what your team hears.
- Sending is always off when NBox starts.
- Playing music to other people may be against your music service's terms, and players can report you for it.
- Needs Windows 11, or Windows 10 version 2004 or newer.

Each sound also has its own **volume** (0–200%) in its **EDIT** dialog, handy for loud or quiet clips.

---

## ⚙️ How it works

```
 Your microphone ─► noise gate ─┐
                                ├─► mixer ─► VB-Audio Virtual Cable ─► "CABLE Output" ─► Valorant / Discord
 Music app (Spotify, ...) ──────┤
 Sound files (in RAM) ──────────┤                                                        (your team hears it)
                                └─► mixer ─► your headphones
                                             (you hear it)
```

- NBox records your real mic, mixes it with your sounds, and plays the result into
  **VB-Audio Virtual Cable**, a virtual audio device that works like a cable from an output to an input.
- The game uses the other end of that cable, **CABLE Output**, as its microphone.
- The audio engine is written in **Rust** and talks to Windows audio (WASAPI) directly for low latency.
  Sounds are decoded into memory ahead of time so hotkeys trigger instantly.

### The on/off virtual cable
Turning a device on/off normally needs admin rights. During install, NBox registers two small
Windows scheduled tasks, `\NBox\CableOn` and `\NBox\CableOff`, that use Windows' own
device tools (`Enable-PnpDevice` and `pnputil`). NBox runs them on open/close, so **no admin prompt is needed after install**.
`CableOff` also runs at boot, in case NBox was ever force-closed with the cable on.

---

## 🛡️ Is it safe? Can I get banned?

- NBox **does not** inject into, read the memory of, or send input to any game. It is a normal Windows
  audio app; the game only sees a microphone. This is the same approach used by popular soundboard
  and voice-changer apps.
- Hotkeys use the standard Windows `RegisterHotKey` API, not keyboard hooks.
- **Use it responsibly.** Spamming sounds can get you reported for comms abuse by other players.
  Keep it fun. 🙂

> NBox is a fan-made project and is **not affiliated with, endorsed by, or supported by Riot Games**.
> Valorant is a trademark of Riot Games, Inc.

---

## 🧰 Troubleshooting

| Problem | Fix |
|---|---|
| Status says **OFFLINE** | VB-Cable isn't installed or was turned off. Click **Get VB-Cable**, **Retry** or **Repair** in the banner. Reinstalling NBox also fixes it. |
| Teammates don't hear anything | In the game, set the input device to **CABLE Output**. Make sure voice chat is on and in open-mic mode (or hold push-to-talk). |
| Teammates hear sounds but not my voice | **Send my voice** must be on, and the **Microphone** in *Devices* must be your real mic. Lower the **Noise gate**. |
| My PC has no sound after installing | Windows may have made VB-Cable the default speaker. Click the taskbar speaker icon and pick your real speakers/headphones. |
| Start of sounds is cut off in game | Lower the game's mic sensitivity threshold, or use open mic. |
| A hotkey doesn't work | Another app may already use that key (NBox shows a red message). Pick another one, e.g. a numpad key. |
| I opened NBox in the middle of a match | The game may not notice the cable coming back. Re-select **CABLE Output** in voice settings. |
| *"Windows protected your PC"* | Click **More info → Run anyway**. The app isn't code-signed yet. |

**Hear exactly what your team hears:** Win + R → `mmsys.cpl` → *Recording* → **CABLE Output** →
*Properties* → *Listen* → tick **Listen to this device**. Remember to untick it afterwards.

---

## 🗑️ Uninstalling

Settings → Apps → Installed apps → **NBox** → Uninstall.

This removes NBox and its scheduled tasks and leaves VB-Cable switched **on** as a normal audio device,
because other apps may use it. To remove VB-Cable too, uninstall it with
[VB-Audio's setup](https://vb-audio.com/Cable/) (run `VBCABLE_Setup_x64.exe` → *Remove Driver*).

Your sound library is kept in `%APPDATA%\com.nbox.soundboard`. Delete that folder to remove it.

---

## 🛠️ Building from source

### Prerequisites
- [Node.js](https://nodejs.org/) 20+
- [Rust](https://rustup.rs/) (stable)
- [Visual Studio C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the
  *Desktop development with C++* workload
- [VB-Audio Virtual Cable](https://vb-audio.com/Cable/), to actually route audio while developing

### Run in development
```bash
git clone https://github.com/SB-025/NBox.git
cd NBox
npm install
npm run tauri dev
```
The UI hot-reloads; Rust changes rebuild and restart the app automatically.

### Build the installer
```bash
npm run tauri build
```
Output: `src-tauri/target/release/bundle/nsis/NBox_x.y.z_x64-setup.exe`

In a dev build, the banner's **Set up** button registers the cable on/off tasks (one admin prompt),
the same thing the installer does.

### Releasing a new version
1. Bump `version` in `src-tauri/tauri.conf.json` and `package.json`.
2. Commit, then tag and push:
   ```bash
   git tag v0.2.0
   git push origin v0.2.0
   ```
3. GitHub Actions (`.github/workflows/release.yml`) builds the installer and publishes the release
   (about 10 minutes). The README's download button points to `releases/latest/download/NBox-Setup.exe`,
   so it serves the new version automatically.

---

## 🗂️ Project structure

```
NBox/
├─ src/                          React + TypeScript UI
│  ├─ App.tsx                    Main screen: sound grid, top bar, notices
│  ├─ components/
│  │  ├─ MixerPanel.tsx          Right panel: mic, sounds, devices, setup help
│  │  ├─ MusicPanel.tsx          Music bar: pick an app by logo, share its sound
│  │  ├─ EditDialog.tsx          Edit a sound: name, volume, hotkey, delete
│  │  ├─ HotkeyInput.tsx         Press-a-key hotkey recorder
│  │  ├─ Controls.tsx            Pixel slider, toggle, segmented level meter
│  │  └─ PixelLogo.tsx           Pixel-art logo (same grid as the app icon)
│  ├─ api.ts                     Typed calls into the Rust backend
│  ├─ ui.ts                      Shared theme classes
│  └─ index.css                  Black/orange pixel theme (Tailwind v4)
├─ src-tauri/                    Rust backend (Tauri 2)
│  ├─ src/
│  │  ├─ main.rs                 App setup, commands, global hotkeys, cable on/off lifecycle
│  │  ├─ audio/engine.rs         Real-time engine: mic → gate → mixer → cable + headphone monitor
│  │  ├─ audio/music.rs          Captures one app's sound (Spotify, browser, ...)
│  │  ├─ audio/decoder.rs        Audio file decoding (symphonia)
│  │  ├─ audio/dsp.rs            Noise gate, resampler, soft clipper, atomics
│  │  ├─ icons.rs                App logos for the music bar
│  │  ├─ cable.rs                VB-Cable detection and on/off via scheduled tasks
│  │  ├─ library.rs              Sound library + settings (JSON in %APPDATA%)
│  │  └─ state.rs                Shared app state
│  ├─ scripts/                   PowerShell helpers run by the installer
│  │  ├─ install-vbcable.ps1     Download VB-Cable from vb-audio.com, verify signature, install
│  │  ├─ cable-tasks.ps1         Register the CableOn / CableOff tasks
│  │  └─ uninstall-cleanup.ps1   Remove tasks on uninstall
│  ├─ windows/hooks.nsh          NSIS installer hooks
│  └─ tauri.conf.json            App + installer configuration
└─ .github/workflows/release.yml Builds the installer on version tags
```

### Tech stack

| Part | Technology |
|---|---|
| App shell | [Tauri 2](https://tauri.app) |
| UI | React 19, TypeScript, Tailwind CSS 4, Vite |
| Audio I/O | [cpal](https://github.com/RustAudio/cpal) (WASAPI) |
| Decoding | [symphonia](https://github.com/pdeljanov/Symphonia) |
| Lock-free buffers | [rtrb](https://github.com/mgeier/rtrb) |
| Installer | NSIS (via Tauri bundler) |

---

## 🤝 Contributing

Issues and pull requests are welcome!

1. Fork the repo and create a branch: `git checkout -b my-feature`
2. Make your change and check it builds: `npm run build` and `cd src-tauri && cargo build`
3. Open a pull request describing what you changed and why.

Ideas: tray icon mode, per-sound cooldowns, sound folders/categories, importing audio from a URL,
song controls and hotkeys for shared music.

---

## 🙏 Credits

- **[VB-Audio Virtual Cable](https://vb-audio.com/Cable/)** by VB-Audio Software. NBox relies on it to
  reach the game's mic. It's **donationware**; if NBox is useful to you, please consider supporting its author.
  NBox does not bundle or redistribute VB-Cable; the installer downloads it from VB-Audio's website.
- Fonts: [Press Start 2P](https://fonts.google.com/specimen/Press+Start+2P) by CodeMan38 and
  [Pixelify Sans](https://fonts.google.com/specimen/Pixelify+Sans) by Stefie Justprince, both under the
  SIL Open Font License.
- Built with [Tauri](https://tauri.app), [cpal](https://github.com/RustAudio/cpal) and
  [symphonia](https://github.com/pdeljanov/Symphonia).

---

## 📄 License

NBox is released under the [MIT License](LICENSE).
