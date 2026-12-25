import { useRef, useState } from "react";
import { Icon } from "@iconify/react";

import type { ClipEntry } from "../../../services/clip-service";
import { cn } from "../../../lib/utils";
import { formatClipLength } from "../../../utils/time-utils";
import { ClipIconButton } from "../ClipIconButton";
import { ClipThumbnail } from "../ClipThumbnail";
import type { Translate } from "../editor/shared";
import { useWindowDrag } from "../editor/useWindowDrag";
import { moved, partSeconds, SHORTEST_PART, type MontagePart } from "./montage";
import { PartTrim } from "./PartTrim";

export function MontageList({
  parts,
  entryOf,
  disabled,
  onChange,
  onThumbnail,
  t,
}: {
  parts: MontagePart[];
  entryOf: (path: string) => ClipEntry | undefined;
  disabled: boolean;
  onChange: (update: (parts: MontagePart[]) => MontagePart[]) => void;
  onThumbnail: () => void;
  t: Translate;
}) {
  const list = useRef<HTMLOListElement>(null);
  const [dragged, setDragged] = useState<string | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [said, setSaid] = useState("");

  const move = (path: string, to: (from: number) => number) => {
    const from = parts.findIndex((part) => part.path === path);
    const next = moved(parts, from, to(from));
    if (next === parts) return;
    onChange((current) => moved(current, current.findIndex((part) => part.path === path), next.findIndex((part) => part.path === path)));
    const place = next.findIndex((part) => part.path === path) + 1;
    setSaid(t("clips.montage.moved", { name: parts[from].name, place, total: parts.length }));
  };

  useWindowDrag(
    disabled ? null : dragged,
    (event, path) => {
      const rows = [...(list.current?.children ?? [])];
      const from = parts.findIndex((part) => part.path === path);
      const middle = (row: Element) => {
        const box = row.getBoundingClientRect();
        return box.top + box.height / 2;
      };
      const above = rows.filter((row, index) => index < from && event.clientY < middle(row)).length;
      const below = rows.filter((row, index) => index > from && event.clientY > middle(row)).length;
      if (above + below > 0) move(path, (at) => at - above + below);
    },
    () => setDragged(null),
  );

  return (
    <>
      <ol ref={list} className={cn("flex flex-col gap-2", dragged && "cursor-grabbing")}>
        {parts.map((part, index) => {
          const entry = entryOf(part.path);
          const canTrim = entry !== undefined && part.seconds !== null && part.seconds > SHORTEST_PART;
          const whole = part.start === 0 && part.end === null;
          return (
            <li
              key={part.path}
              className={cn(
                "rounded-lg border bg-black/30",
                entry ? "border-white/10" : "border-red-400/50",
                dragged === part.path && "border-white/40 bg-white/10",
              )}
            >
              <div className="flex items-center gap-3 p-2">
                <button
                  type="button"
                  disabled={disabled}
                  aria-label={t("clips.montage.drag", { name: part.name })}
                  onPointerDown={(event) => {
                    if (event.button !== 0) return;
                    list.current?.setPointerCapture(event.pointerId);
                    setDragged(part.path);
                  }}
                  onKeyDown={(event) => {
                    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
                    event.preventDefault();
                    move(part.path, (from) => from + (event.key === "ArrowUp" ? -1 : 1));
                  }}
                  className={cn(
                    "flex w-10 shrink-0 touch-none select-none items-center justify-center gap-1 self-stretch rounded font-minecraft text-sm text-white/60",
                    disabled ? "cursor-not-allowed opacity-40" : "cursor-grab hover:bg-white/10 hover:text-white active:cursor-grabbing",
                  )}
                >
                  <Icon icon="solar:hamburger-menu-linear" className="h-4 w-4" />
                  {index + 1}
                </button>

                <div className="w-24 shrink-0 overflow-hidden rounded">
                  {entry ? (
                    <ClipThumbnail clip={entry} onStored={onThumbnail} />
                  ) : (
                    <div className="flex aspect-video items-center justify-center bg-black">
                      <Icon icon="solar:danger-triangle-bold" className="h-5 w-5 text-red-300" />
                    </div>
                  )}
                </div>

                <div className="min-w-0 flex-1">
                  <p className="truncate font-minecraft text-sm normal-case text-white" title={part.name}>
                    {part.name}
                  </p>
                  <p className={cn("font-minecraft text-xs", entry ? "text-white/60" : "text-red-300")}>
                    {!entry
                      ? t("clips.montage.gone")
                      : part.seconds === null
                        ? "–:––"
                        : whole
                          ? formatClipLength(part.seconds)
                          : t("clips.montage.part_of", {
                              part: formatClipLength(partSeconds(part)),
                              whole: formatClipLength(part.seconds),
                            })}
                  </p>
                </div>

                <div className="flex shrink-0 items-center gap-1.5">
                  <ClipIconButton
                    icon="solar:scissors-bold"
                    label={t("clips.montage.trim", { name: part.name })}
                    withTooltip={false}
                    aria-expanded={open === part.path}
                    disabled={disabled || !canTrim}
                    onClick={() => setOpen((current) => (current === part.path ? null : part.path))}
                    className={cn(!whole && "text-yellow-400")}
                  />
                  <ClipIconButton
                    icon="solar:alt-arrow-up-bold"
                    label={t("clips.montage.up", { name: part.name })}
                    withTooltip={false}
                    disabled={disabled || index === 0}
                    onClick={() => move(part.path, (from) => from - 1)}
                  />
                  <ClipIconButton
                    icon="solar:alt-arrow-down-bold"
                    label={t("clips.montage.down", { name: part.name })}
                    withTooltip={false}
                    disabled={disabled || index === parts.length - 1}
                    onClick={() => move(part.path, (from) => from + 1)}
                  />
                  <ClipIconButton
                    icon="mdi:close"
                    label={t("clips.montage.remove", { name: part.name })}
                    withTooltip={false}
                    tone="danger"
                    disabled={disabled}
                    onClick={() => onChange((current) => current.filter((other) => other.path !== part.path))}
                  />
                </div>
              </div>

              {open === part.path && canTrim && (
                <PartTrim
                  part={part}
                  disabled={disabled}
                  onChange={(next) =>
                    onChange((current) => current.map((other) => (other.path === next.path ? next : other)))
                  }
                  t={t}
                />
              )}
            </li>
          );
        })}
      </ol>
      <span role="status" className="sr-only">
        {said}
      </span>
    </>
  );
}
