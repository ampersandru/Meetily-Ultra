/** Display-only: retain every original turn for saving, export and later review. */
export function isGuestOnly(speaker?: string | null): boolean {
 return typeof speaker==='string' && /^guest(?:\s+\d+)?$/i.test(speaker.trim());
}
export function visibleLiveTurns<T extends {speaker?: string | null}>(turns:T[],hideGuest:boolean):T[]{
 return hideGuest?turns.filter(turn=>!isGuestOnly(turn.speaker)):turns;
}
