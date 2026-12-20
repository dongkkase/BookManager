import test from 'node:test';
import { checkRenderer } from '../scripts/regression/renderer.mjs';

test('화면 꾸미기에서 선택·방향키·슬라이더 저장과 실패 복구를 확인한다', t =>
    checkRenderer(t, 'appearance', { emulateFocus: true }));
