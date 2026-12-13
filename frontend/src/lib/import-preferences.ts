/** Only import choices are retained; URLs, titles and file paths are never saved. */
export function readImportPreferences<T extends object>(
  key: string,
  defaults: T,
): T {
  try {
    const saved = JSON.parse(
      localStorage.getItem(`meetily:import:${key}`) ?? "{}",
    );
    const result = { ...defaults };
    for (const k of Object.keys(defaults) as (keyof T)[]) {
      if (saved && typeof saved[k] === typeof defaults[k]) result[k] = saved[k];
    }
    return result;
  } catch {
    return { ...defaults };
  }
}
export function saveImportPreferences(key: string, value: object) {
  try {
    localStorage.setItem(`meetily:import:${key}`, JSON.stringify(value));
  } catch {}
}
export const processingDefaults = {
  summary: false,
  reindex: false,
  indexVideoFrames: false,
  useFileDate: false,
};
