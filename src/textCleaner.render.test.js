import test from 'node:test';
import { checkRenderer } from '../scripts/regression/renderer.mjs';

test('텍본 정리기는 열기 순서, 본문별 찾기·실행 취소, 즉시 저장과 이탈 보호를 유지한다',
    t => checkRenderer(t, 'textCleaner'));
