import { useState } from "react";
import { api, fmtDuration, SoundEntry } from "../api";
import { btnGhost, btnPrimary, field, sectionTitle } from "../ui";
import { Slider } from "./Controls";
import HotkeyInput from "./HotkeyInput";

export default function EditDialog({
  sound,
  onClose,
  onSaved,
  notify,
}: {
  sound: SoundEntry;
  onClose: () => void;
  onSaved: () => Promise<void>;
  notify: (m: string) => void;
}) {
  const [name, setName] = useState(sound.name);
  const [volume, setVolume] = useState(sound.volume);
  const [hotkey, setHotkey] = useState(sound.hotkey);
  const [confirmDelete, setConfirmDelete] = useState(false);

  const save = async () => {
    try {
      const errs = await api.updateSound(sound.id, name, volume, hotkey);
      if (errs.length) notify(errs.join(" "));
      await onSaved();
      onClose();
    } catch (e) {
      notify(String(e));
    }
  };

  const remove = async () => {
    try {
      await api.removeSound(sound.id);
      await onSaved();
      onClose();
    } catch (e) {
      notify(String(e));
    }
  };

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-black/85" onMouseDown={onClose}>
      <div
        className="px-shadow w-[440px] border-2 border-orange bg-panel"
        onMouseDown={(e) => e.stopPropagation()}
      >
        {/* Title bar */}
        <div className="flex items-center justify-between bg-orange px-4 py-2.5">
          <h3 className="font-pixel text-[10px] uppercase leading-none text-black">Edit sound</h3>
          <button onClick={onClose} className="font-pixel text-[10px] leading-none text-black hover:text-white" title="Close">
            X
          </button>
        </div>

        <div className="space-y-5 p-5">
          <label className="block">
            <div className="mb-1.5 flex justify-between">
              <span className={sectionTitle}>Name</span>
              <span className="text-sm text-dim">{fmtDuration(sound.duration)}</span>
            </div>
            <input
              autoFocus
              value={name}
              onChange={(e) => setName(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && save()}
              className={field}
            />
          </label>

          <Slider label="Volume" value={volume} onChange={setVolume} />

          <div>
            <div className={`${sectionTitle} mb-1.5`}>Hotkey</div>
            <HotkeyInput value={hotkey} onChange={setHotkey} />
            <div className="mt-1 text-[13px] text-dim">Backspace clears. Numpad keys work best in game.</div>
          </div>

          <div className="flex items-center justify-between border-t-2 border-line pt-4">
            {confirmDelete ? (
              <button
                onClick={remove}
                className="border-2 border-black bg-red-600 px-4 py-2.5 font-pixel text-[10px] uppercase leading-none text-white hover:bg-red-500"
              >
                Sure?
              </button>
            ) : (
              <button onClick={() => setConfirmDelete(true)} className="text-sm text-dim hover:text-red-400">
                Delete
              </button>
            )}
            <div className="flex gap-3">
              <button onClick={onClose} className={btnGhost}>
                Cancel
              </button>
              <button onClick={save} className={btnPrimary}>
                Save
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
