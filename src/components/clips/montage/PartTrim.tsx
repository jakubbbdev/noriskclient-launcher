import { useRef } from "react";

import { mediaSrc } from "../../../utils/media-src";
import { RangeSlider } from "../../ui/RangeSlider";
import type { Translate } from "../editor/shared";
import { trimmed, type MontagePart } from "./montage";

const STEP = 0.1;

export function PartTrim({
  part,
  disabled,
  onChange,
  t,
}: {
  part: MontagePart;
  disabled: boolean;
  onChange: (part: MontagePart) => void;
  t: Translate;
}) {
  const video = useRef<HTMLVideoElement>(null);
  const shown = useRef(part.start);
  if (part.seconds === null) return null;

  const seconds = part.seconds;
  const show = (edge: "start" | "end") => (at: number) => {
    const next = trimmed(part, edge, at);
    onChange(next);
    shown.current = edge === "start" ? next.start : Math.max(0, (next.end ?? seconds) - STEP);
    if (video.current) video.current.currentTime = shown.current;
  };
  const edges = [
    { edge: "start" as const, label: t("clips.trim.from"), at: part.start },
    { edge: "end" as const, label: t("clips.trim.to"), at: part.end ?? seconds },
  ];

  return (
    <div className="flex items-center gap-4 border-t border-white/10 p-3">
      <video
        ref={video}
        src={mediaSrc(part.path)}
        muted
        playsInline
        preload="auto"
        onLoadedMetadata={(event) => {
          event.currentTarget.currentTime = shown.current;
        }}
        className="aspect-video w-48 shrink-0 rounded bg-black object-contain"
      />
      <div className="flex min-w-0 flex-1 flex-col gap-3">
        {edges.map(({ edge, label, at }) => (
          <div key={edge} className="flex items-center gap-3 font-minecraft text-xs">
            <span className="w-10 shrink-0 text-white/60">{label}</span>
            <div className="min-w-0 flex-1">
              <RangeSlider
                value={at}
                onChange={show(edge)}
                onChangeEnd={show(edge)}
                min={0}
                max={seconds}
                step={STEP}
                size="sm"
                showValue={false}
                disabled={disabled}
                label={`${part.name}: ${label}`}
              />
            </div>
            <span className="w-14 shrink-0 text-right tabular-nums text-white">{`${at.toFixed(1)} s`}</span>
          </div>
        ))}
      </div>
    </div>
  );
}
