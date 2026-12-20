import test from 'node:test';
import { checkRenderer } from '../scripts/regression/renderer.mjs';

test('공유 탭은 프로토콜별 실행 상태와 주소·계정 수정, 기기 연결 알림과 재진입을 구분한다',
    t => checkRenderer(t, 'sharing'));
