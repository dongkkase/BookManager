import test from 'node:test';
import { checkRenderer } from '../scripts/regression/renderer.mjs';

test('오디오북은 긴 재생목록과 재생 설정, 북마크, 미니플레이어를 한 음원에서 제어한다',
    t => checkRenderer(t, 'audiobook'));
