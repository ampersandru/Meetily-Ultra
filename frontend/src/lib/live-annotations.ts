import { invoke } from "@tauri-apps/api/core";
import { readLiveTitle } from "./live-session";
import { ANNOTATIONS_CHANGED, type Annotation } from "./transcript-editor";
export interface LiveAnnotation {
  annotation: Annotation;
  time: number;
  text: string;
}
const pointer = "ultra-pending-live-annotation-key";
const key = () =>
  readLiveTitle()?.startedAt
    ? `ultra-live-annotations:${readLiveTitle()!.startedAt}`
    : localStorage.getItem(pointer) || "ultra-live-annotations:current";
export function readLiveAnnotations(): LiveAnnotation[] {
  try {
    return JSON.parse(localStorage.getItem(key()) || "[]");
  } catch {
    return [];
  }
}
export function addLiveAnnotation(
  annotation: Annotation,
  time: number,
  text: string,
) {
  if(annotation.kind==='bookmark' && annotation.remove) {
    for(const mark of readLiveAnnotations().filter(m=>m.annotation.kind==='bookmark' && m.annotation.transcriptId===annotation.transcriptId))removeLiveAnnotation(mark.annotation.id);
    return;
  }
  const marks = readLiveAnnotations();
  if(annotation.kind==='bookmark'&&marks.some(m=>m.annotation.kind==='bookmark'&&m.annotation.transcriptId===annotation.transcriptId))return;
  if (marks.length >= 2000)
    throw new Error("This call has reached the annotation limit");
  marks.push({ annotation, time, text });
  localStorage.setItem(key(), JSON.stringify(marks));
  localStorage.setItem(pointer, key());
  window.dispatchEvent(new Event(ANNOTATIONS_CHANGED));
}
export async function transferLiveAnnotations(meetingId: string) {
  const storageKey = key();
  const marks = readLiveAnnotations();
  if (!marks.length) return;
  const saved = await invoke<string[]>("save_live_annotations", {
    meetingId,
    marks,
  });
  const remaining = marks.filter((m) => !saved.includes(m.annotation.id));
  if (remaining.length) {
    localStorage.setItem(storageKey, JSON.stringify(remaining));
    throw new Error(
      `${remaining.length} annotations could not be matched safely; the live draft was retained`,
    );
  }
  localStorage.removeItem(storageKey);
  if (localStorage.getItem(pointer) === storageKey)
    localStorage.removeItem(pointer);
}

export function removeLiveAnnotation(id: string) {
  localStorage.setItem(
    key(),
    JSON.stringify(readLiveAnnotations().filter((m) => m.annotation.id !== id)),
  );
  window.dispatchEvent(new Event(ANNOTATIONS_CHANGED));
}
