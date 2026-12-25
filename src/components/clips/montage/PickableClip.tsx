import type { ReactNode } from "react";

import { useThemeStore } from "../../../store/useThemeStore";
import { cn } from "../../../lib/utils";

export function PickableClip({
  picking,
  place,
  name,
  onToggle,
  children,
}: {
  picking: boolean;
  place: number;
  name: string;
  onToggle: () => void;
  children: ReactNode;
}) {
  const accentColor = useThemeStore((state) => state.accentColor);
  const on = place > 0;

  return (
    <div className="relative min-w-0">
      <div ref={(element) => { element?.toggleAttribute("inert", picking); }}>{children}</div>
      {picking && (
        <button
          type="button"
          aria-pressed={on}
          aria-label={name}
          onClick={onToggle}
          onContextMenu={(event) => event.preventDefault()}
          className={cn(
            "absolute inset-0 z-30 rounded-lg border-2 transition-colors",
            on ? "bg-transparent" : "border-transparent bg-black/40 hover:bg-black/20",
          )}
          style={on ? { borderColor: accentColor.value } : undefined}
        >
          <span
            className="absolute left-2 top-2 flex h-7 min-w-7 items-center justify-center rounded border border-white/40 bg-black/60 px-1.5 font-minecraft text-sm text-white"
            style={on ? { backgroundColor: accentColor.value } : undefined}
          >
            {on ? place : ""}
          </span>
        </button>
      )}
    </div>
  );
}
