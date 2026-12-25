import type { JoinRequest, JoinShape, JoinTransition } from "../../../services/clip-montage-service";

export const FEWEST_PARTS = 2;
export const MOST_PARTS = 50;
export const LONGEST_MINUTES = 30;
export const SHORTEST_PART = 0.5;
export const TRANSITION_SECONDS = { min: 0.25, max: 1.5, step: 0.25 };

const BYTES_PER_MEGABYTE = 1_000_000;

export interface MontagePart {
  path: string;
  name: string;
  seconds: number | null;
  start: number;
  end: number | null;
}

export interface MontageSetup {
  shape: JoinShape;
  lines: number | null;
  transition: JoinTransition;
  transitionSeconds: number;
  megabytes: number | null;
}

export const DEFAULT_SETUP: MontageSetup = {
  shape: "source",
  lines: null,
  transition: "crossfade",
  transitionSeconds: 0.5,
  megabytes: null,
};

export type MontageProblem = "few" | "many" | "missing" | "long" | null;

export function toggled(picked: string[], path: string): string[] {
  if (picked.includes(path)) return picked.filter((entry) => entry !== path);
  return picked.length < MOST_PARTS ? [...picked, path] : picked;
}

export function moved<T>(entries: T[], from: number, to: number): T[] {
  const target = Math.min(entries.length - 1, Math.max(0, to));
  if (from === target || !(from in entries)) return entries;
  const next = [...entries];
  next.splice(target, 0, ...next.splice(from, 1));
  return next;
}

export function measured(part: MontagePart, seconds: number): MontagePart {
  return part.seconds === null && Number.isFinite(seconds) && seconds > 0 ? { ...part, seconds } : part;
}

export function trimmed(part: MontagePart, edge: "start" | "end", at: number): MontagePart {
  if (part.seconds === null || part.seconds < SHORTEST_PART) return part;
  const end = part.end ?? part.seconds;
  if (edge === "start") return { ...part, start: Math.min(Math.max(0, at), end - SHORTEST_PART) };
  const next = Math.max(Math.min(part.seconds, at), part.start + SHORTEST_PART);
  return { ...part, end: next >= part.seconds ? null : next };
}

export function partSeconds(part: MontagePart): number {
  const end = part.end ?? part.seconds;
  return end === null ? 0 : Math.max(0, end - part.start);
}

export function totalSeconds(parts: MontagePart[], setup: MontageSetup): number {
  const lengths = parts.map(partSeconds);
  const sum = lengths.reduce((all, length) => all + length, 0);
  if (setup.transition !== "crossfade") return sum;
  return lengths
    .slice(1)
    .reduce((all, length, index) => all - Math.min(setup.transitionSeconds, lengths[index] / 2, length / 2), sum);
}

export function problemOf(parts: MontagePart[], missing: number, seconds: number): MontageProblem {
  if (missing > 0) return "missing";
  if (parts.length < FEWEST_PARTS) return "few";
  if (parts.length > MOST_PARTS) return "many";
  return seconds > LONGEST_MINUTES * 60 ? "long" : null;
}

export function requestOf(parts: MontagePart[], setup: MontageSetup): JoinRequest {
  return {
    parts: parts.map((part) => ({
      path: part.path,
      startSeconds: part.start > 0 ? part.start : null,
      endSeconds: part.end,
    })),
    shape: setup.shape,
    lines: setup.lines,
    transition: setup.transition,
    transitionSeconds: setup.transitionSeconds,
    maxBytes: setup.megabytes === null ? null : setup.megabytes * BYTES_PER_MEGABYTE,
  };
}
