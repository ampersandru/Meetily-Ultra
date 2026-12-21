import {test,expect} from 'bun:test';
import {mediaPreview} from '../src/lib/media-preview-queue';
test('preview work is bounded, deduplicated and failures do not poison retries',async()=>{
 let active=0,maximum=0,calls=0;const releases:(()=>void)[]=[];
 const load=async()=>{calls++;maximum=Math.max(maximum,++active);await new Promise<void>(r=>releases.push(r));active--;return 'data:image/png;base64,fixture';};
 const first=mediaPreview('account-a:frame1',load),duplicate=mediaPreview('account-a:frame1',load),second=mediaPreview('account-a:frame2',load),third=mediaPreview('account-b:frame1',load);
 await Promise.resolve();await Promise.resolve();expect(calls).toBe(2);expect(maximum).toBe(2);releases.shift()!();await first;await duplicate;await new Promise(r=>setTimeout(r,0));expect(calls).toBe(3);while(releases.length)releases.shift()!();await Promise.all([second,third]);expect(maximum).toBe(2);
 expect(await mediaPreview('account-a:frame1',async()=>{throw new Error('Should use cache');})).toContain('fixture');
 await expect(mediaPreview('failure',async()=>{throw new Error('HTTP 500');})).rejects.toThrow('HTTP 500');expect(await mediaPreview('failure',async()=>'recovered')).toBe('recovered');
});
