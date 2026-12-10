/** Match timed tokens to canonical transcript text without changing saved words or times.
 * Providers differ: Whisper often includes leading spaces, Cohere returns bare words.
 * Use source text for all separators, including languages that do not use spaces.
 * Incomplete/mismatched timings fall back to ordinary text rather than dropping speech.
 */
export function timedTranscriptText(text: string, words: ReadonlyArray<{ text: string }>): string[] | null {
  if (!words.length) return null;
  let cursor = 0;
  const display: string[] = [];
  const separators = /^[\s\p{P}]*$/u;
  for (const word of words) {
    const token = word.text.trim();
    if (!token) return null;
    const start = text.indexOf(token, cursor);
    if (start < 0 || !separators.test(text.slice(cursor, start))) return null;
    const end = start + token.length;
    display.push(text.slice(cursor, end));
    cursor = end;
  }
  const tail = text.slice(cursor);
  if (!separators.test(tail)) return null;
  display[display.length - 1] += tail;
  return display;
}
