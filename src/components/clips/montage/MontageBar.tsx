import { Icon } from "@iconify/react";

import { Button } from "../../ui/buttons/Button";
import type { Translate } from "../editor/shared";
import { FEWEST_PARTS, MOST_PARTS } from "./montage";

export function MontageBar({
  count,
  onStart,
  onStop,
  onOpen,
  t,
}: {
  count: number | null;
  onStart: () => void;
  onStop: () => void;
  onOpen: () => void;
  t: Translate;
}) {
  if (count === null) {
    return (
      <Button
        variant="secondary"
        size="xs"
        className="shrink-0"
        icon={<Icon icon="solar:clapperboard-edit-bold" className="h-4 w-4" />}
        onClick={onStart}
      >
        {t("clips.montage.open")}
      </Button>
    );
  }

  return (
    <div
      role="status"
      className="sticky top-0 z-40 flex flex-wrap items-center gap-3 rounded-lg border border-white/10 bg-black/80 px-3 py-2 backdrop-blur-sm"
    >
      <span className="min-w-0 flex-1 font-minecraft text-sm text-white/80">
        {count === 0
          ? t("clips.montage.pick")
          : count >= MOST_PARTS
            ? t("clips.montage.many", { most: MOST_PARTS })
            : t("clips.montage.picked", { count })}
      </span>
      <Button variant="secondary" size="xs" onClick={onStop}>
        {t("common.cancel")}
      </Button>
      <Button variant="default" size="xs" disabled={count < FEWEST_PARTS} onClick={onOpen}>
        {t("clips.montage.next")}
      </Button>
    </div>
  );
}
