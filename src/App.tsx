import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, fmtDuration, fmtHotkey, MixerPatch, Snapshot, SoundEntry } from "./api";
import MixerPanel from "./components/MixerPanel";
import MusicPanel from "./components/MusicPanel";
import EditDialog from "./components/EditDialog";
import { PixelLogo, Wordmark } from "./components/PixelLogo";
import { btnGhost, btnIcon, btnPrimary, field } from "./ui";

const AUDIO_EXT = ["mp3", "wav", "ogg", "flac", "m4a", "aac", "aiff", "mkv", "webm"];
type Playing = Record<number, { start: number; end: number }>;

export default function App() {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [playing, setPlaying] = useState<Playing>({});
  const [editing, setEditing] = useState<SoundEntry | null>(null);
  const [query, setQuery] = useState("");
  const [dragging, setDragging] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const [now, setNow] = useState(performance.now());
  const [cableBusy, setCableBusy] = useState(false);
  const toastTimer = useRef<number>(0);
  const soundsRef = useRef<SoundEntry[]>([]);
  soundsRef.current = snap?.sounds ?? [];

  const notify = useCallback((m: string) => {
    setToast(m);
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 5000);
  }, []);

  const refresh = useCallback(async () => {
    try {
      setSnap(await api.snapshot());
    } catch (e) {
      notify(String(e));
    }
  }, [notify]);

  const markPlaying = useCallback((id: number) => {
    const s = soundsRef.current.find((x) => x.id === id);
    if (!s) return;
    const t = performance.now();
    setPlaying((p) => ({ ...p, [id]: { start: t, end: t + s.duration * 1000 } }));
  }, []);

  const importPaths = useCallback(
    async (paths: string[]) => {
      if (!paths.length) return;
      try {
        const r = await api.importSounds(paths);
        if (r.errors.length) notify(`Couldn't import: ${r.errors.join(" · ")}`);
        else notify(`Added ${r.added} sound${r.added === 1 ? "" : "s"}`);
      } catch (e) {
        notify(String(e));
      }
      await refresh();
    },
    [notify, refresh],
  );

  // Initial load + backend events.
  useEffect(() => {
    refresh();
    const unsubs = [
      listen<number>("sound-played", (e) => markPlaying(e.payload)),
      listen("stopped-all", () => setPlaying({})),
      listen<string>("nbox-error", (e) => notify(e.payload)),
      listen("status-changed", () => refresh()),
    ];
    return () => unsubs.forEach((p) => p.then((f) => f()));
  }, [refresh, markPlaying, notify]);

  // Drag & drop files onto the window.
  useEffect(() => {
    const p = getCurrentWebview().onDragDropEvent((ev) => {
      const d = ev.payload;
      if (d.type === "enter" || d.type === "over") setDragging(true);
      else if (d.type === "leave") setDragging(false);
      else if (d.type === "drop") {
        setDragging(false);
        importPaths(d.paths);
      }
    });
    return () => {
      p.then((f) => f());
    };
  }, [importPaths]);

  // Animate progress bars while anything is playing.
  const anyPlaying = Object.keys(playing).length > 0;
  useEffect(() => {
    if (!anyPlaying) return;
    const t = window.setInterval(() => {
      const n = performance.now();
      setNow(n);
      setPlaying((p) => {
        const next: Playing = {};
        let changed = false;
        for (const [k, v] of Object.entries(p)) {
          if (v.end > n) next[Number(k)] = v;
          else changed = true;
        }
        return changed ? next : p;
      });
    }, 50);
    return () => window.clearInterval(t);
  }, [anyPlaying]);

  const play = async (id: number) => {
    try {
      await api.play(id);
      markPlaying(id);
    } catch (e) {
      notify(String(e));
    }
  };

  const stop = async (id: number) => {
    await api.stop(id);
    setPlaying((p) => {
      const next = { ...p };
      delete next[id];
      return next;
    });
  };

  const stopAll = async () => {
    await api.stopAll();
    setPlaying({});
  };

  const pickFiles = async () => {
    const sel = await open({ multiple: true, filters: [{ name: "Audio", extensions: AUDIO_EXT }] });
    if (!sel) return;
    importPaths(Array.isArray(sel) ? sel : [sel]);
  };

  const patchMixer = (p: MixerPatch) => {
    setSnap((s) => (s ? { ...s, settings: { ...s.settings, ...p } } : s));
    api.setMixer(p).catch((e) => notify(String(e)));
  };

  const retryDevices = async () => {
    setCableBusy(true);
    try {
      await api.refreshCable();
    } catch (e) {
      notify(String(e));
    }
    setCableBusy(false);
    await refresh();
  };

  const setupCable = async () => {
    setCableBusy(true);
    try {
      await api.setupCable();
      notify("Done! VB-Cable now turns on with NBox and off when you close it.");
    } catch (e) {
      notify(String(e));
    }
    setCableBusy(false);
    await refresh();
  };

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = snap?.sounds ?? [];
    return q ? list.filter((s) => s.name.toLowerCase().includes(q)) : list;
  }, [snap, query]);

  if (!snap) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-5 bg-ink">
        <PixelLogo size={64} />
        <div className="font-pixel text-[10px] uppercase text-orange">
          Loading<span className="px-blink">_</span>
        </div>
      </div>
    );
  }

  const cableOk = !!snap.status.cable;
  const cableStarting = !cableOk && snap.cableStarting;
  // The missing-cable notice below already covers that error.
  const problems = [
    ...(snap.libraryWarning ? [snap.libraryWarning] : []),
    ...(cableStarting ? [] : snap.status.errors.filter((e) => !e.startsWith("Virtual cable not found"))),
    ...snap.hotkeyErrors,
  ];

  return (
    <div className="flex h-full select-none flex-col bg-ink text-text">
      {/* Top bar */}
      <header className="flex h-16 shrink-0 items-center gap-4 border-b-2 border-orange bg-panel px-5">
        <Wordmark />
        <span
          className={`border-2 px-2 py-1.5 font-pixel text-[8px] uppercase leading-none ${
            cableOk ? "border-orange text-orange" : "border-line text-dim"
          }`}
          title={snap.status.cable ?? "No virtual cable"}
        >
          {cableOk ? (
            <>
              <span className="px-blink">■</span> Live
            </>
          ) : cableStarting ? (
            "Cable on…"
          ) : (
            "Offline"
          )}
        </span>

        <input
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search sounds..."
          className={`${field} ml-auto w-60!`}
        />
        <button onClick={pickFiles} className={btnGhost}>
          + Add
        </button>
        <button
          onClick={stopAll}
          className={btnPrimary}
          title={snap.settings.stopHotkey ? `Hotkey: ${fmtHotkey(snap.settings.stopHotkey)}` : undefined}
        >
          Stop all
        </button>
      </header>

      {/* Notices */}
      {snap.cable.installed && !snap.cable.autoControl && (
        <Notice
          text={
            <>
              <b className="text-orange">Auto cable:</b> let NBox switch VB-Cable on when it opens and off when it closes.
              Windows asks for admin permission once.
            </>
          }
        >
          <button onClick={setupCable} disabled={cableBusy} className={btnPrimary}>
            {cableBusy ? "Waiting…" : "Set up"}
          </button>
        </Notice>
      )}
      {snap.cable.installed && snap.cable.autoControl && !cableOk && !cableStarting && (
        <Notice
          text={
            <>
              <b className="text-orange">The virtual cable didn't turn on.</b> Your game can't hear NBox until it does.
            </>
          }
        >
          <button onClick={retryDevices} disabled={cableBusy} className={btnPrimary}>
            {cableBusy ? "Checking…" : "Retry"}
          </button>
          <button
            onClick={setupCable}
            disabled={cableBusy}
            className={btnGhost}
            title="Sets up the cable switch again. Windows asks for admin permission."
          >
            Repair
          </button>
        </Notice>
      )}
      {!snap.cable.installed && !cableStarting && (
        <Notice
          text={
            <>
              <b className="text-orange">Virtual cable not found.</b> NBox sends audio to your game through VB-Audio
              Virtual Cable (free). Install it, then click Retry.
            </>
          }
        >
          <button onClick={() => openUrl("https://vb-audio.com/Cable/")} className={btnPrimary}>
            Get VB-Cable
          </button>
          <button onClick={retryDevices} disabled={cableBusy} className={btnGhost}>
            {cableBusy ? "Checking…" : "Retry"}
          </button>
        </Notice>
      )}
      {problems.length > 0 && (
        <div className="border-b-2 border-line bg-panel px-5 py-2 text-sm text-orange-hot">
          ! {problems.join(" · ")}
        </div>
      )}

      <div className="flex min-h-0 flex-1">
        <div className="flex min-w-0 flex-1 flex-col">
          <main className="min-h-0 flex-1 overflow-y-auto p-5">
            {snap.sounds.length === 0 ? (
              <EmptyState onAdd={pickFiles} />
            ) : visible.length === 0 ? (
              <div className="pt-16 text-center text-dim">No sounds match "{query}"</div>
            ) : (
              <div className="grid grid-cols-[repeat(auto-fill,minmax(180px,1fr))] gap-4">
                {visible.map((s) => {
                  const p = playing[s.id];
                  const prog = p ? Math.min(1, (now - p.start) / Math.max(1, p.end - p.start)) : undefined;
                  return (
                    <SoundTile
                      key={s.id}
                      sound={s}
                      progress={prog}
                      onPlay={() => play(s.id)}
                      onStop={() => stop(s.id)}
                      onEdit={() => setEditing(s)}
                    />
                  );
                })}
              </div>
            )}
          </main>
          <MusicPanel settings={snap.settings} onPatch={patchMixer} notify={notify} />
        </div>

        <MixerPanel snap={snap} onPatch={patchMixer} onRefresh={refresh} notify={notify} />
      </div>

      {editing && <EditDialog sound={editing} onClose={() => setEditing(null)} onSaved={refresh} notify={notify} />}

      {dragging && (
        <div className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center bg-black/80">
          <div className="border-4 border-dashed border-orange px-14 py-12 text-center">
            <div className="font-pixel text-[14px] uppercase text-orange">Drop to add</div>
            <div className="mt-3 text-dim">mp3 · wav · ogg · flac · m4a</div>
          </div>
        </div>
      )}

      {toast && (
        <div className="px-shadow fixed bottom-52 left-5 z-50 max-w-xl border-2 border-orange bg-panel px-4 py-3 text-sm">
          {toast}
        </div>
      )}
    </div>
  );
}

function Notice({ text, children }: { text: ReactNode; children: ReactNode }) {
  return (
    <div className="flex items-center gap-4 border-b-2 border-line bg-panel px-5 py-3 text-sm">
      <div className="flex-1 leading-snug">{text}</div>
      {children}
    </div>
  );
}

function SoundTile({
  sound,
  progress,
  onPlay,
  onStop,
  onEdit,
}: {
  sound: SoundEntry;
  progress: number | undefined;
  onPlay: () => void;
  onStop: () => void;
  onEdit: () => void;
}) {
  const active = progress !== undefined;
  return (
    <div
      className={`group relative overflow-hidden border-2 transition-colors ${
        active ? "px-shadow border-orange bg-orange/10" : "border-line bg-panel hover:border-orange"
      }`}
    >
      <button onClick={onPlay} className="block w-full p-4 pb-5 text-left">
        <div
          className={`line-clamp-2 min-h-[2.5em] break-words text-[17px] font-semibold leading-tight ${active ? "text-orange" : ""}`}
          title={sound.name}
        >
          {sound.name}
        </div>
        <div className="mt-2 flex items-center gap-2 text-sm text-dim">
          <span className="tabular-nums">{fmtDuration(sound.duration)}</span>
          {sound.hotkey && (
            <kbd className="border-2 border-line bg-raised px-1.5 py-0.5 font-sans text-[12px] leading-none text-orange">
              {fmtHotkey(sound.hotkey)}
            </kbd>
          )}
          {sound.volume !== 1 && <span>{Math.round(sound.volume * 100)}%</span>}
        </div>
      </button>
      <div className="absolute bottom-3.5 right-2 flex gap-1 opacity-0 transition-opacity group-hover:opacity-100">
        {active && (
          <button onClick={onStop} className={btnIcon} title="Stop">
            Stop
          </button>
        )}
        <button onClick={onEdit} className={btnIcon} title="Edit">
          Edit
        </button>
      </div>
      {/* Segmented pixel progress bar */}
      {active && (
        <div className="absolute inset-x-0 bottom-0 h-1.5 bg-black">
          <div
            className="h-full bg-orange"
            style={{
              width: `${Math.ceil(progress! * 20) * 5}%`,
              backgroundImage: "repeating-linear-gradient(90deg, transparent 0 6px, #000 6px 8px)",
            }}
          />
        </div>
      )}
    </div>
  );
}

function EmptyState({ onAdd }: { onAdd: () => void }) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-6 text-center">
      <PixelLogo size={96} />
      <div>
        <div className="font-pixel text-[14px] uppercase text-orange">No sounds yet</div>
        <div className="mt-3 text-dim">Drag audio files here, or add them from your PC.</div>
      </div>
      <button onClick={onAdd} className={btnPrimary}>
        + Add sounds
      </button>
    </div>
  );
}
