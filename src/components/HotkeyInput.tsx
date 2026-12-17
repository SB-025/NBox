import { useState } from "react";
import { fmtHotkey } from "../api";

const MODIFIERS = ["Control", "Shift", "Alt", "Meta", "AltGraph"];

/** Click, then press a key combo. Backspace/Delete clears, Esc cancels. */
export default function HotkeyInput({
  value,
  onChange,
}: {
  value: string | null;
  onChange: (v: string | null) => void;
}) {
  const [recording, setRecording] = useState(false);

  return (
    <button
      type="button"
      onClick={() => setRecording(true)}
      onBlur={() => setRecording(false)}
      onKeyDown={(e) => {
        if (!recording) return;
        e.preventDefault();
        e.stopPropagation();
        if (e.key === "Escape") return setRecording(false);
        const anyMod = e.ctrlKey || e.altKey || e.shiftKey;
        if ((e.key === "Backspace" || e.key === "Delete") && !anyMod) {
          onChange(null);
          return setRecording(false);
        }
        if (MODIFIERS.includes(e.key)) return;
        const parts: string[] = [];
        if (e.ctrlKey) parts.push("Ctrl");
        if (e.altKey) parts.push("Alt");
        if (e.shiftKey) parts.push("Shift");
        parts.push(e.code);
        onChange(parts.join("+"));
        setRecording(false);
      }}
      className={`w-full border-2 px-3 py-2 text-left text-[15px] ${
        recording ? "border-orange bg-orange/10 text-orange" : "border-line bg-raised text-text hover:border-orange"
      }`}
    >
      {recording ? (
        <>
          Press keys<span className="px-blink">_</span> <span className="text-dim">(Esc cancels)</span>
        </>
      ) : value ? (
        <span className="text-orange">{fmtHotkey(value)}</span>
      ) : (
        <span className="text-dim">Click to set</span>
      )}
    </button>
  );
}
