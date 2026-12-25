import { useEffect, useRef } from "react";

import { mediaSrc } from "../../../utils/media-src";
import type { MontagePart } from "./montage";

const PATIENCE_MS = 10_000;

function lengthOf(path: string): Promise<number> {
  return new Promise((resolve) => {
    const video = document.createElement("video");
    const settle = (seconds: number) => {
      clearTimeout(timer);
      video.onloadedmetadata = null;
      video.onerror = null;
      video.removeAttribute("src");
      video.load();
      resolve(seconds);
    };
    const timer = setTimeout(() => settle(Number.NaN), PATIENCE_MS);
    video.preload = "metadata";
    video.onloadedmetadata = () => settle(video.duration);
    video.onerror = () => settle(Number.NaN);
    video.src = mediaSrc(path);
  });
}

export function useMeasuredLengths(parts: MontagePart[], onLength: (path: string, seconds: number) => void) {
  const report = useRef(onLength);
  report.current = onLength;
  const unknown = useRef(parts.filter((part) => part.seconds === null).map((part) => part.path));

  useEffect(() => {
    let alive = true;
    void (async () => {
      for (const path of unknown.current) {
        const seconds = await lengthOf(path);
        if (!alive) return;
        report.current(path, seconds);
      }
    })();
    return () => {
      alive = false;
    };
  }, []);
}
