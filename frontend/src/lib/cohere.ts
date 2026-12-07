export interface CohereModel {
  name: string;
  family: 'nano' | 'full';
  quant: string;
  size_bytes: number;
  size_mb: number;
  status: 'Available' | 'Missing';
}
export const COHERE_LANGUAGES = ['auto', 'en', 'fr', 'de', 'it', 'es', 'pt', 'el', 'nl', 'pl', 'zh', 'ja', 'ko', 'vi', 'ar'];
export interface CohereProgress {
  model: string;
  percent: number;
  phase: 'downloading' | 'verifying' | 'ready' | 'error';
  error?: string | null;
}
export function cohereLabel(model: Pick<CohereModel, 'family' | 'quant'>): string {
  return `Cohere ${model.family === 'nano' ? 'Nano' : 'Transcribe 2'} · ${model.quant}`;
}
export function cohereBusy(progress: CohereProgress | null): boolean {
  return progress?.phase === 'downloading' || progress?.phase === 'verifying';
}
