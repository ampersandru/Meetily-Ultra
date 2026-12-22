'use client';
import { useEffect, useState } from 'react';
import {
  HIDE_GUEST_LIVE_EVENT,
  readAlwaysHideGuestLive,
  writeAlwaysHideGuestLive,
} from '@/lib/live-transcript-filter';

export function LiveGuestFilterSetting({compact=false}:{compact?:boolean}={}) {
  const [enabled, setEnabled] = useState(false);

  useEffect(() => {
    const sync = () => setEnabled(readAlwaysHideGuestLive());
    sync();
    window.addEventListener(HIDE_GUEST_LIVE_EVENT, sync);
    return () => window.removeEventListener(HIDE_GUEST_LIVE_EVENT, sync);
  }, []);

  const toggle = (next: boolean) => {
    setEnabled(next);
    writeAlwaysHideGuestLive(next);
  };

  return (
    <section className={compact?"space-y-2":"space-y-2 rounded-xl border border-af-border p-5"}>
      <label className="flex items-start gap-3 text-sm font-medium text-af-text">
        <input
          type="checkbox"
          className="mt-0.5"
          checked={enabled}
          onChange={(e) => toggle(e.target.checked)}
        />
        <span>Always hide Guest segments when recording</span>
      </label>
      <p className="text-xs leading-relaxed text-af-text-3">
        Display only. Saved transcripts, audio, and exports always keep every segment. Guest can mean an unidentified speaker, short or uncertain speech, or background noise/model hallucinations — not guaranteed ghosts. Named speakers and You remain visible, and you can override this per call while recording.
      </p>
    </section>
  );
}
