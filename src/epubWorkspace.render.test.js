import test from 'node:test';
import { checkRenderer } from '../scripts/regression/renderer.mjs';

test('EPUB 제작은 원고·장별 이력, 소스와 본문 키, 검사 후 복귀와 출력 경로를 보존한다',
    t => checkRenderer(t, 'epubWorkspace'));
