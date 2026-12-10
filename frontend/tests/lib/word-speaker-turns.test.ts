import {expect,test} from 'bun:test';
import {projectWordSpeakerTurns} from '../../src/lib/word-speaker-turns';
import type {TranscriptSegmentData} from '../../src/types';
const words=[{wordID:'a',text:'Hello',startTime:100,endTime:400},{wordID:'b',text:'world.',startTime:500,endTime:900}];
const source:TranscriptSegmentData={id:'original',text:'Hello world.',speaker:'Speaker 1 + Speaker 2',timestamp:0,endTime:1,words};
const projection={id:'original',turns:[{text:'Hello',speaker:'Speaker 1',timestamp:.1,endTime:.4,words:[{endTime:400,startTime:100,text:'Hello',wordID:'a'}]},{text:' world.',speaker:'Speaker 2',timestamp:.5,endTime:.9,words:[words[1]]}]};
test('speaker display preserves exact text, word identities and seek times without mutating source',()=>{
 const before=JSON.stringify(source);const result=projectWordSpeakerTurns([source],[projection]);
 expect(result).toHaveLength(2);expect(result.map(s=>s.text).join('')).toBe(source.text);
 expect(result.flatMap(s=>s.words??[])).toEqual(words);expect(result[1].timestamp).toBe(.5);
 expect(result.every(s=>s.displayOnlySpeakerTurn)).toBe(true);expect(JSON.stringify(source)).toBe(before);
});
test('partial text or stale word times cannot replace the canonical transcript',()=>{
 const partial={...projection,turns:[projection.turns[0]]};
 expect(projectWordSpeakerTurns([source],[partial])).toEqual([source]);
 const stale={...projection,turns:projection.turns.map(t=>({...t,words:t.words.map(w=>({...w,startTime:999}))}))};
 expect(projectWordSpeakerTurns([source],[stale])).toEqual([source]);
 expect(projectWordSpeakerTurns([source],[])).toEqual([source]);
});
