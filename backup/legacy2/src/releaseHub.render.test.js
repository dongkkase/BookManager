import test from 'node:test';
import { checkRenderer } from '../scripts/regression/renderer.mjs';

test('업데이트·도움말은 재조회 경계, 읽던 위치와 편집 보호, 동의 전 대기를 유지한다',
    t => checkRenderer(t, 'releaseHub'));
