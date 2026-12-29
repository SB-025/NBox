import { useCallback, useEffect, useState } from "react";
import { api, MixerPatch, MusicApp, MusicInfo, Settings } from "../api";
import { sectionTitle } from "../ui";
import { Meter, Slider, Toggle, useLevels } from "./Controls";

const BROWSERS = ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe"];

/** Bar below the sounds: sends one app's sound (Spotify, YT Music in a browser, ...) to the game. */
export default function MusicPanel({
  settings,
  onPatch,
  notify,
}: {
  settings: Settings;
  onPatch: (p: MixerPatch) => void;
  notify: (m: string) => void;
}) {
  const [, , level] = useLevels();
  const [info, setInfo] = useState<MusicInfo | null>(null);
  const [exe, setExe] = useState(settings.musicApp);

  const refresh = useCallback(async () => {
    try {
      setInfo(await api.music());
    } catch {
      /* try again on the next tick */
    }
  }, []);

  // Keeps the app list and status current as apps open and close.
  useEffect(() => {
    refresh();
    const t = window.setInterval(refresh, 2000);
    return () => window.clearInterval(t);
  }, [refresh]);

  const apply = async (nextExe: string | null, enabled: boolean) => {
    setExe(nextExe);
    setInfo((i) => (i ? { ...i, enabled } : i));
    try {
      await api.setMusic(nextExe, enabled);
    } catch (e) {
      notify(String(e));
    }
    await refresh();
  };

  const apps = info?.apps ?? [];
  const enabled = info?.enabled ?? false;
  const selected = apps.find((a) => a.exe === exe);
  const name = selected?.name ?? "the app";
  const { text, alert } = describe();

  function describe(): { text: string; alert?: boolean } {
    if (!exe) return { text: "Pick an app to share its sound with your team." };
    if (!enabled) {
      return BROWSERS.includes(exe)
        ? { text: "Everything this browser plays will be sent, not just one tab." }
        : { text: `Turn on "Send to game" to share ${name}.` };
    }
    switch (info?.status.state) {
      case "live":
        return { text: level > 0.0005 ? `Your team hears ${name}.` : `Ready. Play something in ${name}.`, alert: true };
      case "waiting":
        return { text: `Open ${name} to start.`, alert: true };
      case "noCable":
        return { text: "The virtual cable is off, so your team can't hear this.", alert: true };
      case "error":
        return { text: info.status.error ?? "Couldn't capture this app.", alert: true };
      default:
        return { text: "Starting..." };
    }
  }

  return (
    <section className={`shrink-0 border-t-2 bg-panel px-5 py-4 ${enabled ? "border-orange" : "border-line"}`}>
      <div className="mb-3 flex items-center gap-4">
        <h2 className={sectionTitle}>&gt; Music</h2>
        <p className={`min-w-0 truncate text-[13px] ${alert ? "text-orange-hot" : "text-dim"}`} title={text}>
          {text}
        </p>
      </div>
      <div className="flex items-center gap-6">
        <div className="flex min-w-0 flex-1 gap-3 overflow-x-auto pb-1">
          {apps.map((a) => (
            <AppTile
              key={a.exe}
              app={a}
              selected={a.exe === exe}
              sending={a.exe === exe && enabled}
              // Switching apps turns sending off, so a new app is never shared by accident.
              onClick={() => a.exe !== exe && apply(a.exe, false)}
            />
          ))}
          {info && apps.length === 0 && (
            <p className="py-6 text-sm text-dim">Open Spotify, or YT Music in your browser, and it shows up here.</p>
          )}
        </div>
        <div className="w-52 shrink-0 space-y-2">
          <Toggle
            label="Send to game"
            checked={enabled}
            onChange={(v) => (exe ? apply(exe, v) : notify("Pick an app first."))}
          />
          <Meter level={enabled ? level : 0} />
          <Slider label="Music volume" value={settings.musicVolume} onChange={(v) => onPatch({ musicVolume: v })} />
        </div>
      </div>
    </section>
  );
}

function AppTile({
  app,
  selected,
  sending,
  onClick,
}: {
  app: MusicApp;
  selected: boolean;
  sending: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={selected}
      title={app.open ? app.name : `${app.name} (not open)`}
      className={`relative flex w-24 shrink-0 flex-col items-center gap-2 border-2 px-2 py-3 ${
        selected ? "border-orange bg-orange/10 text-orange" : "border-line bg-raised text-text hover:border-orange"
      }`}
    >
      {app.icon ? (
        <img src={app.icon} alt="" draggable={false} className={`size-9 ${app.open ? "" : "opacity-40 grayscale"}`} />
      ) : (
        <span className="flex size-9 items-center justify-center bg-line font-pixel text-[14px] text-text">
          {app.name.charAt(0)}
        </span>
      )}
      <span className="w-full truncate text-center text-[13px] leading-tight">{app.name}</span>
      {sending && <span className="px-blink absolute right-1.5 top-1.5 size-2 bg-orange" />}
    </button>
  );
}
