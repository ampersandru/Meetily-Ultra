import { expect, test } from 'bun:test';
import { timedTranscriptText } from '../../src/lib/timed-transcript-text';
const words = (...tokens: string[]) => tokens.map(text => ({ text }));
test('bare Cohere words retain canonical spaces, punctuation and line breaks', () => {
  const text = 'Hello, this is Cohere.\nPlease, Please, Please!';
  const result = timedTranscriptText(text, words('Hello,', 'this', 'is', 'Cohere.', 'Please,', 'Please,', 'Please!'));
  expect(result?.join('')).toBe(text);
  expect(result?.[1]).toBe(' this');
  expect(result?.[4]).toBe('\nPlease,');
});
test('Whisper leading spaces are not duplicated and punctuation comes from source', () => {
  expect(timedTranscriptText('Hello, world!', words(' Hello', ' world'))).toEqual(['Hello', ', world!']);
  expect(timedTranscriptText("I'm here.", words('I', "'m", 'here.'))?.join('')).toBe("I'm here.");
});
test('unspaced scripts remain unspaced and repeated tokens align in order', () => {
  expect(timedTranscriptText('你好世界。', words('你好', '世界'))?.join('')).toBe('你好世界。');
  expect(timedTranscriptText('Please, please, please.', words('Please,', 'please,', 'please.'))?.join('')).toBe('Please, please, please.');
});
test('incomplete or mismatched timings fall back without losing canonical speech', () => {
  expect(timedTranscriptText('Hello missing world.', words('Hello', 'world.'))).toBeNull();
  expect(timedTranscriptText('Hello world.', words('Hello'))).toBeNull();
  expect(timedTranscriptText('Hello.', words('goodbye'))).toBeNull();
  expect(timedTranscriptText('Hello.', words(''))).toBeNull();
  expect(timedTranscriptText('Hello.', [])).toBeNull();
});
