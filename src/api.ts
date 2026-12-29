import { invoke } from "@tauri-apps/api/core";

export type SoundEntry = {
  id: number;
  name: string;
  file: string;
  volume: number;
  hotkey: string | null;
  duration: number;
};

export type Settings = {
  micDevice: string | null;
  cableDevice: string | null;
  monitorDevice: string | null;
  micVolume: number;
  soundVolume: number;
  monitorVolume: number;
  gateDb: number;
  micEnabled: boolean;
  monitorEnabled: boolean;
  stopHotkey: string | null;
  musicApp: string | null;
  musicVolume: number;
};

export type EngineStatus = {
  mic: string | null;
  cable: string | null;
  monitor: string | null;
  cableRate: number;
  errors: string[];
};

export type CableInfo = { installed: boolean; autoControl: boolean };

export type DeviceList = { inputs: string[]; outputs: string[] };

export type Snapshot = {
  settings: Settings;
  sounds: SoundEntry[];
  status: EngineStatus;
  devices: DeviceList;
  hotkeyErrors: string[];
  cable: CableInfo;
  cableStarting: boolean;
  libraryWarning: string | null;
};

export type MusicApp = { exe: string; name: string; open: boolean; icon: string | null };

export type MusicInfo = {
  apps: MusicApp[];
  enabled: boolean;
  status: { state: "off" | "noCable" | "waiting" | "live" | "error"; error: string | null };
};

export type MixerPatch = Partial<
  Pick<Settings, "micVolume" | "soundVolume" | "monitorVolume" | "musicVolume" | "gateDb" | "micEnabled" | "monitorEnabled">
>;

export const api = {
  snapshot: () => invoke<Snapshot>("get_snapshot"),
  setDevices: (mic: string | null, cable: string | null, monitor: string | null) =>
    invoke<EngineStatus>("set_devices", { mic, cable, monitor }),
  setMixer: (patch: MixerPatch) => invoke<void>("set_mixer", { patch }),
  importSounds: (paths: string[]) => invoke<{ added: number; errors: string[] }>("import_sounds", { paths }),
  updateSound: (id: number, name: string, volume: number, hotkey: string | null) =>
    invoke<string[]>("update_sound", { id, name, volume, hotkey }),
  removeSound: (id: number) => invoke<void>("remove_sound", { id }),
  setStopHotkey: (hotkey: string | null) => invoke<string[]>("set_stop_hotkey", { hotkey }),
  play: (id: number) => invoke<void>("play_sound", { id }),
  stop: (id: number) => invoke<void>("stop_sound", { id }),
  stopAll: () => invoke<void>("stop_all"),
  setupCable: () => invoke<CableInfo>("setup_cable_control"),
  refreshCable: () => invoke<CableInfo>("refresh_cable"),
  levels: () => invoke<[number, number, number]>("get_levels"),
  music: () => invoke<MusicInfo>("get_music"),
  setMusic: (exe: string | null, enabled: boolean) => invoke<void>("set_music", { exe, enabled }),
};

export function fmtDuration(sec: number) {
  const s = Math.max(0, Math.round(sec));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

export function fmtHotkey(h: string | null) {
  if (!h) return "";
  return h
    .split("+")
    .map((p) =>
      p
        .replace(/^Key/, "")
        .replace(/^Digit/, "")
        .replace(/^Numpad/, "Num ")
        .replace(/^Arrow/, ""),
    )
    .join(" + ");
}
