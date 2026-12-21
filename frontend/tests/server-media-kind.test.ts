import {test,expect} from 'bun:test';
import {serverAttachmentKind} from '../src/lib/server-attachment-index';
test('server file extensions map to shared preview media categories',()=>{expect(serverAttachmentKind('Photo.JPG','attachment')).toBe('image');expect(serverAttachmentKind('photo.avif')).toBe('image');expect(serverAttachmentKind('clip.mp4','attachment')).toBe('video');expect(serverAttachmentKind('budget.csv')).toBe('csv');expect(serverAttachmentKind('document.pdf')).toBe('pdf');});
