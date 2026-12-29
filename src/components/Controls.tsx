import { useSyncExternalStore, type CSSProperties } from "react";
import { api } from "../api";

export function Slider({
  label,
  value,
  min = 0,
  max = 2,
  step = 0.01,
  format = (v: number) => `${Math.round(v * 100)}%`,
  onChange,
}: {
  label: string;
  value: number;
  min?: number;
  max?: number;
  step?: number;
  format?: (v: number) => string;
  onChange: (v: number) => void;
}) {
  const fill = ((value - min) / (max - min)) * 100;
  return (
    <label className="block">
      <div className="mb-1 flex justify-between text-sm">
        <span className="text-dim">{label}</span>
        <span className="tabular-nums text-orange">{format(value)}</span>
      </div>
      <input
        type="range"
        className="w-full"
        min={min}
        max={max}
        step={step}
        value={value}
        style={{ "--fill": `${fill}%` } as CSSProperties}
        onChange={(e) => onChange(Number(e.target.value))}
      />
    </label>
  );
}

/** Square pixel on/off switch. */
export function Toggle({ label, checked, onChange }: { label: string; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <button
      type="button"
      onClick={() => onChange(!checked)}
      className="group flex w-full items-center justify-between py-1 text-left text-[15px] text-text"
    >
      <span>{label}</span>
      <span className={`relative h-5 w-10 border-2 ${checked ? "border-orange bg-orange/20" : "border-line bg-raised"}`}>
        <span
          className={`absolute top-0.5 h-3 w-4 transition-all duration-100 ${
            checked ? "left-[18px] bg-orange" : "left-0.5 bg-dim group-hover:bg-text"
          }`}
        />
      </span>
    </button>
  );
}

const toPct = (lin: number) => {
  const db = 20 * Math.log10(Math.max(lin, 1e-6));
  return Math.min(100, Math.max(0, ((db + 60) / 60) * 100));
};

const SEGMENTS = 24;

/** Segmented LED-style level meter (dB scale). */
export function Meter({ level, thresholdDb }: { level: number; thresholdDb?: number }) {
  const lit = Math.round((toPct(level) / 100) * SEGMENTS);
  const thrSeg =
    thresholdDb !== undefined && thresholdDb > -90 ? Math.round((toPct(10 ** (thresholdDb / 20)) / 100) * SEGMENTS) : null;
  const open = thrSeg === null || lit >= thrSeg;
  return (
    <div className="flex h-3 gap-[2px]">
      {Array.from({ length: SEGMENTS }, (_, i) => {
        const on = i < lit;
        const hot = i >= SEGMENTS - 3;
        const color = on ? (!open ? "bg-dim" : hot ? "bg-orange-hot" : "bg-orange") : "bg-raised";
        return (
          <div
            key={i}
            className={`flex-1 ${color} ${thrSeg !== null && i === thrSeg ? "outline-2 outline-text" : ""}`}
          />
        );
      })}
    </div>
  );
}

type Levels = [mic: number, out: number, music: number];
let levels: Levels = [0, 0, 0];
let levelTimer = 0;
const levelListeners = new Set<() => void>();

const pollLevels = async () => {
  try {
    const now = await api.levels();
    levels = levels.map((v, i) => Math.max(now[i], v * 0.75)) as Levels;
    levelListeners.forEach((f) => f());
  } catch {
    /* engine not ready */
  }
};

const subscribeLevels = (f: () => void) => {
  if (levelListeners.size === 0) levelTimer = window.setInterval(pollLevels, 50);
  levelListeners.add(f);
  return () => {
    levelListeners.delete(f);
    if (levelListeners.size === 0) window.clearInterval(levelTimer);
  };
};

/** Peak levels with a short visual decay. Reading a peak resets it in the engine, so every
 *  component shares this one poller. */
export function useLevels(): Levels {
  return useSyncExternalStore(subscribeLevels, () => levels);
}
