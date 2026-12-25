import { useCallback, useRef, useState } from "react";
import { toast } from "react-hot-toast";

import { cancelExport, samePath } from "../../../services/clip-service";
import { joinClips, type JoinRequest } from "../../../services/clip-montage-service";
import { logError } from "../../../utils/logging-utils";
import type { Translate } from "../editor/shared";
import { clipFailure, useClipEngineEvents } from "../useClipEngineEvents";
import type { MadeClip } from "../useClipRender";

interface Job {
  destination: string | null;
  cancelled: boolean;
  early: (() => void)[];
}

export function useMontageJob({
  onDone,
  onFailed,
  t,
}: {
  onDone: (made: MadeClip) => void;
  onFailed: () => void;
  t: Translate;
}) {
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [cancelling, setCancelling] = useState(false);
  const job = useRef<Job | null>(null);

  const finish = () => {
    job.current = null;
    setProgress(null);
    setCancelling(false);
  };

  const fail = (message: string) => {
    finish();
    toast.error(message);
    onFailed();
  };

  const forMine = (destination: string | null | undefined, then: () => void) => {
    const current = job.current;
    if (!current || !destination) return;
    if (current.destination === null) {
      current.early.push(() => forMine(destination, then));
      return;
    }
    if (samePath(current.destination, destination)) then();
  };

  useClipEngineEvents({
    clip_export_progress: ({ destination, done, total }) => {
      forMine(destination, () => setProgress({ done, total }));
    },
    clip_joined: (joined) => {
      forMine(joined.path, () => {
        finish();
        onDone({
          path: joined.path,
          gif: false,
          durationSeconds: joined.durationSeconds,
          sizeBytes: joined.sizeBytes,
        });
      });
    },
    clip_export_cancelled: ({ destination }) => {
      forMine(destination, () => {
        finish();
        toast(t("clips.editor.export.cancelled"));
      });
    },
    clip_error: (error) => {
      if (error.code === "protocol" && !error.destination && job.current) {
        fail(t("clips.montage.failed"));
        return;
      }
      forMine(error.destination, () =>
        fail(t(error.code === "clip_too_large" ? "clips.montage.did_not_fit" : "clips.montage.failed")),
      );
    },
    clip_engine_stopped: () => {
      if (job.current) fail(t("clips.montage.failed"));
    },
  });

  const stop = useCallback(
    (destination: string) => {
      cancelExport(destination).catch((e) => {
        logError(`Could not cancel the montage: ${e}`);
        if (job.current) job.current.cancelled = false;
        setCancelling(false);
        toast.error(clipFailure(e, t));
      });
    },
    [t],
  );

  const cancel = useCallback(() => {
    const current = job.current;
    if (!current || current.cancelled) return;
    current.cancelled = true;
    setCancelling(true);
    if (current.destination) stop(current.destination);
  }, [stop]);

  const start = async (request: JoinRequest) => {
    if (job.current) return;
    const current: Job = { destination: null, cancelled: false, early: [] };
    job.current = current;
    setProgress({ done: 0, total: 0 });
    try {
      const destination = await joinClips(request);
      current.destination = destination;
      if (current.cancelled) stop(destination);
      if (job.current === current) current.early.forEach((replay) => replay());
    } catch (e) {
      logError(`Could not start the montage: ${JSON.stringify(e)}`);
      if (job.current === current) fail(clipFailure(e, t, t("clips.montage.failed")));
    }
  };

  const percent = progress && progress.total > 0 ? Math.round((progress.done / progress.total) * 100) : null;

  return {
    running: progress !== null,
    isRunning: () => job.current !== null,
    percent,
    cancelling,
    start,
    cancel,
  };
}
