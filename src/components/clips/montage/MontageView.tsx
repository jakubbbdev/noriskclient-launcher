import { useEffect, useRef, useState } from "react";
import { Icon } from "@iconify/react";

import { useConfirmDialog } from "../../../hooks/useConfirmDialog";
import { samePath, type ClipEntry } from "../../../services/clip-service";
import { useThemeStore } from "../../../store/useThemeStore";
import { formatClipLength } from "../../../utils/time-utils";
import { Button } from "../../ui/buttons/Button";
import { Modal } from "../../ui/Modal";
import { DEFAULT_OUTPUT, outputWarning } from "../editor/output";
import { ResultBar } from "../editor/ResultBar";
import type { Translate } from "../editor/shared";
import type { MadeClip } from "../useClipRender";
import {
  DEFAULT_SETUP,
  FEWEST_PARTS,
  LONGEST_MINUTES,
  measured,
  MOST_PARTS,
  problemOf,
  requestOf,
  totalSeconds,
  type MontagePart,
} from "./montage";
import { MontageList } from "./MontageList";
import { MontageSettings } from "./MontageSettings";
import { useMeasuredLengths } from "./useMeasuredLengths";
import { useMontageJob } from "./useMontageJob";

export function MontageView({
  chosen,
  clips,
  onRefresh,
  onClose,
  t,
}: {
  chosen: ClipEntry[];
  clips: ClipEntry[];
  onRefresh: () => void;
  onClose: (made: boolean) => void;
  t: Translate;
}) {
  const accentColor = useThemeStore((state) => state.accentColor);
  const { confirm, confirmDialog } = useConfirmDialog();
  const [parts, setParts] = useState<MontagePart[]>(() =>
    chosen.map((clip) => ({
      path: clip.path,
      name: clip.name,
      seconds: clip.durationSeconds,
      start: 0,
      end: null,
    })),
  );
  const [setup, setSetup] = useState(DEFAULT_SETUP);
  const [made, setMade] = useState<MadeClip | null>(null);

  const job = useMontageJob({
    onDone: (result) => {
      setMade(result);
      onRefresh();
    },
    onFailed: onRefresh,
    t,
  });

  const entryOf = (path: string) => clips.find((clip) => samePath(clip.path, path));
  useMeasuredLengths(parts, (path, seconds) =>
    setParts((current) => current.map((part) => (part.path === path ? measured(part, seconds) : part))),
  );

  const missing = parts.filter((part) => !entryOf(part.path)).length;
  const seconds = totalSeconds(parts, setup);
  const problem = problemOf(parts, missing, seconds);
  const warning =
    setup.megabytes === null
      ? null
      : outputWarning({ ...DEFAULT_OUTPUT, quality: "size", megabytes: setup.megabytes }, seconds);

  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const close = async () => {
    if (job.isRunning()) {
      const sure = await confirm({
        title: t("clips.montage.stop"),
        message: t("clips.montage.stop_message"),
        confirmText: t("clips.montage.stop_confirm"),
        cancelText: t("clips.montage.stop_keep"),
        type: "warning",
      });
      if (!sure || !mounted.current || !job.isRunning()) return;
      job.cancel();
    }
    onClose(made !== null);
  };

  const note = problem
    ? t(`clips.montage.${problem}`, {
        count: missing,
        fewest: FEWEST_PARTS,
        most: MOST_PARTS,
        minutes: LONGEST_MINUTES,
      })
    : warning === "too_long"
      ? t("clips.montage.too_long", { size: setup.megabytes })
      : warning === "poor"
        ? t("clips.montage.poor", { size: setup.megabytes })
        : null;

  const footer = (
    <div className="flex flex-col gap-3">
      {made && (
        <ResultBar
          made={made}
          color={accentColor.value}
          disabled={job.running}
          onDismiss={() => setMade(null)}
          t={t}
        />
      )}
      <div className="flex items-center gap-4">
        <div className="min-w-0 flex-1 font-minecraft text-xs text-white/60" aria-live="polite">
          {job.running ? (
            <div className="flex flex-col gap-1.5">
              <div
                role="progressbar"
                aria-label={t("clips.montage.title")}
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={job.percent ?? undefined}
                className="h-1.5 overflow-hidden rounded-full border border-white/10 bg-black/40"
              >
                <div
                  className="h-full rounded-full transition-[width] duration-200"
                  style={{ backgroundColor: accentColor.value, width: `${Math.max(2, job.percent ?? 0)}%` }}
                />
              </div>
              <p>
                {job.cancelling
                  ? t("clips.editor.export.cancelling")
                  : job.percent === null
                    ? t("clips.vertical.starting")
                    : t("clips.montage.progress", { percent: job.percent })}
              </p>
            </div>
          ) : (
            <>
              <p className="text-sm text-white">
                {t("clips.montage.total", { length: formatClipLength(seconds), count: parts.length })}
              </p>
              {note && <p className="mt-1 leading-snug text-amber-300">{note}</p>}
            </>
          )}
        </div>
        {job.running ? (
          <Button variant="secondary" size="sm" disabled={job.cancelling} onClick={job.cancel}>
            {t("common.cancel")}
          </Button>
        ) : (
          <Button
            variant="default"
            size="sm"
            disabled={problem !== null}
            icon={<Icon icon="solar:clapperboard-edit-bold" className="h-4 w-4" />}
            onClick={() => {
              setMade(null);
              void job.start(requestOf(parts, setup));
            }}
          >
            {t("clips.montage.create")}
          </Button>
        )}
      </div>
    </div>
  );

  return (
    <>
      <Modal
        title={t("clips.montage.title")}
        titleIcon={<Icon icon="solar:clapperboard-edit-bold" className="h-5 w-5" />}
        titleSubtitle={
          <span className="font-minecraft text-xs text-white/60">{t("clips.montage.subtitle")}</span>
        }
        onClose={() => void close()}
        width="xl"
        closeOnClickOutside={false}
        footer={footer}
      >
        <div className="grid grid-cols-[minmax(0,1fr)_16rem] items-start gap-5 p-4">
          <MontageList
            parts={parts}
            entryOf={entryOf}
            disabled={job.running}
            onChange={setParts}
            onThumbnail={onRefresh}
            t={t}
          />
          <MontageSettings
            setup={setup}
            disabled={job.running}
            onChange={(patch) => setSetup((current) => ({ ...current, ...patch }))}
            t={t}
          />
        </div>
      </Modal>
      {confirmDialog}
    </>
  );
}
