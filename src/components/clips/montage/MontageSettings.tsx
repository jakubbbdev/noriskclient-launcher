import type { ReactNode } from "react";

import type { JoinShape, JoinTransition } from "../../../services/clip-montage-service";
import { RangeSlider } from "../../ui/RangeSlider";
import { Choice } from "../editor/Choice";
import { DISCORD_LIMITS } from "../editor/output";
import type { Translate } from "../editor/shared";
import { TRANSITION_SECONDS, type MontageSetup } from "./montage";

const TRANSITIONS: { value: JoinTransition; label: string }[] = [
  { value: "cut", label: "clips.montage.transition.cut" },
  { value: "crossfade", label: "clips.montage.transition.crossfade" },
  { value: "dip", label: "clips.montage.transition.dip" },
];

const SHAPES: { value: JoinShape; label: string }[] = [
  { value: "source", label: "clips.montage.like_first" },
  { value: "landscape", label: "16:9" },
  { value: "portrait", label: "9:16" },
  { value: "square", label: "1:1" },
];

const LINES: { value: number | null; label: string }[] = [
  { value: null, label: "clips.montage.like_first" },
  { value: 1080, label: "1080p" },
  { value: 720, label: "720p" },
];

const SIZES: { value: number | null; label: string }[] = [
  { value: null, label: "clips.editor.export.standard" },
  ...DISCORD_LIMITS.map((megabytes) => ({ value: megabytes, label: `${megabytes} MB` })),
];

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div role="group" aria-label={title} className="flex flex-col gap-2">
      <h3 className="font-smallcaps text-sm text-white/70">{title}</h3>
      {children}
    </div>
  );
}

export function MontageSettings({
  setup,
  disabled,
  onChange,
  t,
}: {
  setup: MontageSetup;
  disabled: boolean;
  onChange: (patch: Partial<MontageSetup>) => void;
  t: Translate;
}) {
  const choices = <T,>(entries: { value: T; label: string }[], chosen: T, pick: (value: T) => void) => (
    <div className="grid grid-cols-2 gap-2">
      {entries.map((entry) => (
        <Choice key={entry.label} on={entry.value === chosen} disabled={disabled} onPick={() => pick(entry.value)}>
          {entry.label.startsWith("clips.") ? t(entry.label) : entry.label}
        </Choice>
      ))}
    </div>
  );

  return (
    <div className="flex flex-col gap-5">
      <Group title={t("clips.montage.transition")}>
        {choices(TRANSITIONS, setup.transition, (transition) => onChange({ transition }))}
        {setup.transition !== "cut" && (
          <div className="flex items-center gap-3">
            <div className="min-w-0 flex-1">
              <RangeSlider
                value={setup.transitionSeconds}
                onChange={(transitionSeconds) => onChange({ transitionSeconds })}
                {...TRANSITION_SECONDS}
                size="sm"
                showValue={false}
                disabled={disabled}
                label={t("clips.montage.transition_length")}
              />
            </div>
            <span className="w-14 shrink-0 text-right font-minecraft text-xs tabular-nums text-white">
              {`${setup.transitionSeconds.toFixed(2)} s`}
            </span>
          </div>
        )}
      </Group>
      <Group title={t("clips.editor.shape.label")}>
        {choices(SHAPES, setup.shape, (shape) => onChange({ shape }))}
        <p className="font-minecraft text-xs leading-relaxed text-white/50">{t("clips.montage.shape_hint")}</p>
      </Group>
      <Group title={t("clips.montage.resolution")}>
        {choices(LINES, setup.lines, (lines) => onChange({ lines }))}
      </Group>
      <Group title={t("clips.montage.size")}>
        {choices(SIZES, setup.megabytes, (megabytes) => onChange({ megabytes }))}
      </Group>
    </div>
  );
}
