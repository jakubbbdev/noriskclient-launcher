import { invoke } from "@tauri-apps/api/core";

export type JoinShape = "source" | "landscape" | "portrait" | "square";

export type JoinTransition = "cut" | "crossfade" | "dip";

export interface JoinPart {
  path: string;
  startSeconds: number | null;
  endSeconds: number | null;
}

export interface JoinRequest {
  parts: JoinPart[];
  shape: JoinShape;
  lines: number | null;
  transition: JoinTransition;
  transitionSeconds: number;
  maxBytes: number | null;
}

export interface JoinedClip {
  path: string;
  sources: string[];
  width: number;
  height: number;
  fps: number;
  durationSeconds: number;
  sizeBytes: number;
}

export async function joinClips(montage: JoinRequest): Promise<string> {
  return invoke<string>("clip_join", { montage });
}
