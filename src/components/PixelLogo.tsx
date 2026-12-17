/** NBox pixel-art logo mark. O = orange, D = deep orange shadow, . = black.
 *  The app icon (src-tauri/icons) is rendered from this same grid. */
export const LOGO_GRID = [
  "OOOOOOOOOOOOOOOO",
  "O..............O",
  "O..............O",
  "O..OOOO....OO..O",
  "O..OOOOD...OOD.O",
  "O..OODOO...OOD.O",
  "O..OODOOD..OOD.O",
  "O..OOD.OO..OOD.O",
  "O..OOD.OOD.OOD.O",
  "O..OOD..OO.OOD.O",
  "O..OOD..OODOOD.O",
  "O..OOD...OOOOD.O",
  "O..OOD....OOOD.O",
  "O...DD.....DDD.O",
  "O..............O",
  "OOOOOOOOOOOOOOOO",
];

const FILL: Record<string, string> = { O: "var(--color-orange)", D: "var(--color-orange-deep)" };

export function PixelLogo({ size = 32 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" shapeRendering="crispEdges" aria-label="NBox">
      <rect width="16" height="16" fill="#000" />
      {LOGO_GRID.flatMap((row, y) =>
        [...row].map((ch, x) => (FILL[ch] ? <rect key={`${x}-${y}`} x={x} y={y} width="1" height="1" fill={FILL[ch]} /> : null)),
      )}
    </svg>
  );
}

/** Logo mark + "NBOX" wordmark. */
export function Wordmark() {
  return (
    <div className="flex items-center gap-3">
      <PixelLogo size={30} />
      <span className="font-pixel text-[15px] leading-none tracking-wider text-text">
        <span className="text-orange">N</span>BOX
      </span>
    </div>
  );
}
