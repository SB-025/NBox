import { useState, type ReactNode } from "react";
import { api, MixerPatch, Snapshot } from "../api";
import { Meter, Slider, Toggle, useLevels } from "./Controls";
import HotkeyInput from "./HotkeyInput";
import { sectionTitle } from "../ui";

export default function MixerPanel({
  snap,
  onPatch,
  onRefresh,
  notify,
}: {
  snap: Snapshot;
  onPatch: (p: MixerPatch) => void;
  onRefresh: () => Promise<void>;
  notify: (m: string) => void;
}) {
  const s = snap.settings;
  const [micLevel, outLevel] = useLevels();
  const [helpOpen, setHelpOpen] = useState(false);

  const setDevice = async (which: "mic" | "cable" | "monitor", value: string) => {
    const v = value || null;
    try {
      const st = await api.setDevices(
        which === "mic" ? v : s.micDevice,
        which === "cable" ? v : s.cableDevice,
        which === "monitor" ? v : s.monitorDevice,
      );
      if (st.errors.length) notify(st.errors.join(" "));
    } catch (e) {
      notify(String(e));
    }
    await onRefresh();
  };

  const setStopKey = async (h: string | null) => {
    try {
      const errs = await api.setStopHotkey(h);
      if (errs.length) notify(errs.join(" "));
    } catch (e) {
      notify(String(e));
    }
    await onRefresh();
  };

  return (
    <aside className="flex w-80 shrink-0 flex-col gap-4 overflow-y-auto border-l-2 border-line bg-ink p-4">
      <Section title="Microphone">
        <Toggle label="Send my voice" checked={s.micEnabled} onChange={(v) => onPatch({ micEnabled: v })} />
        <Meter level={micLevel} thresholdDb={s.gateDb} />
        <Slider label="Mic volume" value={s.micVolume} onChange={(v) => onPatch({ micVolume: v })} />
        <Slider
          label="Noise gate"
          value={s.gateDb}
          min={-91}
          max={-10}
          step={1}
          format={(v) => (v <= -90 ? "Off" : `${v} dB`)}
          onChange={(v) => onPatch({ gateDb: v <= -90 ? -100 : v })}
        />
        <p className="text-[13px] leading-snug text-dim">
          Raise the gate until the meter goes grey while you're silent (white mark = threshold).
        </p>
      </Section>

      <Section title="Sounds">
        <Meter level={outLevel} />
        <Slider label="Volume teammates hear" value={s.soundVolume} onChange={(v) => onPatch({ soundVolume: v })} />
        <Toggle label="Play in my headphones" checked={s.monitorEnabled} onChange={(v) => onPatch({ monitorEnabled: v })} />
        <Slider label="Headphone volume" value={s.monitorVolume} onChange={(v) => onPatch({ monitorVolume: v })} />
        <div>
          <div className="mb-1 text-sm text-dim">Stop-all hotkey</div>
          <HotkeyInput value={s.stopHotkey} onChange={setStopKey} />
        </div>
      </Section>

      <Section title="Devices">
        <DeviceSelect
          label="Microphone"
          value={s.micDevice}
          active={snap.status.mic}
          options={snap.devices.inputs.filter((d) => !/cable/i.test(d))}
          onChange={(v) => setDevice("mic", v)}
        />
        <DeviceSelect
          label="Virtual cable (to game)"
          value={s.cableDevice}
          active={snap.status.cable}
          options={snap.devices.outputs}
          onChange={(v) => setDevice("cable", v)}
        />
        <DeviceSelect
          label="Headphones"
          value={s.monitorDevice}
          active={snap.status.monitor}
          options={snap.devices.outputs.filter((d) => !/cable/i.test(d))}
          onChange={(v) => setDevice("monitor", v)}
        />
      </Section>

      <Section title="Valorant setup">
        <button className="text-left text-sm text-orange hover:text-orange-hot" onClick={() => setHelpOpen(!helpOpen)}>
          {helpOpen ? "[-] Hide steps" : "[+] Show steps"}
        </button>
        {helpOpen && (
          <ol className="list-decimal space-y-1.5 pl-5 text-[13px] leading-snug text-dim marker:text-orange">
            <li>Valorant → Settings → Audio → Voice Chat.</li>
            <li>
              Input Device: <b className="text-text">CABLE Output (VB-Audio Virtual Cable)</b>.
            </li>
            <li>
              Turn on Team / Party voice. Use <b className="text-text">open mic</b> (activation), or hold push-to-talk
              while a sound plays.
            </li>
            <li>Lower Valorant's mic sensitivity threshold if the start of sounds gets cut.</li>
            <li>Pick hotkeys Valorant doesn't use (e.g. numpad keys); NBox captures them system-wide.</li>
          </ol>
        )}
      </Section>
    </aside>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="space-y-3 border-2 border-line bg-panel p-4">
      <h2 className={sectionTitle}>&gt; {title}</h2>
      {children}
    </section>
  );
}

function DeviceSelect({
  label,
  value,
  active,
  options,
  onChange,
}: {
  label: string;
  value: string | null;
  active: string | null;
  options: string[];
  onChange: (v: string) => void;
}) {
  return (
    <label className="block">
      <div className="mb-1 text-sm text-dim">{label}</div>
      <select
        value={value ?? ""}
        onChange={(e) => onChange(e.target.value)}
        className="w-full cursor-pointer border-2 border-line bg-raised px-2 py-1.5 text-sm text-text outline-none hover:border-orange focus:border-orange"
      >
        <option value="">Auto{active ? ` (${active})` : ""}</option>
        {options.map((o) => (
          <option key={o} value={o}>
            {o}
          </option>
        ))}
      </select>
      {!active && <div className="mt-1 text-[13px] text-orange-hot">! Not connected</div>}
    </label>
  );
}
