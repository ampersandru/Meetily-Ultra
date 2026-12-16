import {test,expect} from 'bun:test';
import {visibleLiveTurns} from '../src/lib/live-transcript-filter';
test('hide only Guest turns without deleting history or named overlaps',()=>{
 const rows=[{speaker:'Guest'},{speaker:'Rafal Lolo'},{speaker:'Guest & Alice'},{speaker:'You'},{speaker:'Guest 2'}];
 expect(visibleLiveTurns(rows,true)).toEqual([rows[1],rows[2],rows[3]]);
 expect(rows).toHaveLength(5);expect(visibleLiveTurns(rows,false)).toBe(rows);
});
