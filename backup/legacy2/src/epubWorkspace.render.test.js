import test from 'node:test';
import { checkRenderer } from '../scripts/regression/renderer.mjs';

test('EPUB 제작은 원고·장별 이력, 편집 단축키, 팝업 포커스와 검사 후 출력 경로를 보존한다',
    t => checkRenderer(t, 'epubWorkspace', { emulateFocus: true }));
