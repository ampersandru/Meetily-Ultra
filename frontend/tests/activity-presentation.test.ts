import {test,expect} from 'bun:test';
import {formatMB,activityPriority,showsProgress} from '../src/lib/activity-presentation';
test('active work sorts before queued/history and queued jobs never show progress',()=>{expect(['failed','queued','running','done'].sort((a,b)=>activityPriority(a)-activityPriority(b))).toEqual(['running','queued','failed','done']);expect(showsProgress('queued')).toBe(false);expect(showsProgress('running')).toBe(true);expect(formatMB(40213449)).toBe('40.21 MB');});
