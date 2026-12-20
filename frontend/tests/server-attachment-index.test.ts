import {test,expect} from 'bun:test';
import {attachmentIndexStatus,requireVisualIndex} from '../src/lib/server-attachment-index';
test('empty completed receipts and active failures remain distinct from searchable content',()=>{
 expect(attachmentIndexStatus({name:'text.txt'},{indexedAt:1,chunkCount:0})).toBe('no searchable content');
 expect(attachmentIndexStatus({name:'photo.jpg'},{indexedAt:1,visualVersion:1,visualEmbedded:0})).toBe('visual reindex needed');
 expect(attachmentIndexStatus({name:'photo.jpg'},{indexedAt:1,visualVersion:1,visualEmbedded:1,jobState:'failed'})).toBe('failed');
 expect(attachmentIndexStatus({name:'text.txt'},null)).toBe('stored');
});

test('first visual-capable server remains compatible before capability advertisement',async()=>{
 const paths:string[]=[];await requireVisualIndex(async <T>(path:string)=>{paths.push(path);return (path.endsWith('/capabilities')?{features:{}}:{visualVersion:null}) as T;},'asset');expect(paths).toEqual(['api/v1/capabilities','api/v1/assets/asset/index']);
});
