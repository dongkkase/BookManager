import assert from 'node:assert/strict';
import test from 'node:test';
import { resolveComicTagCleanupPaths, applyComicTagCleanupToMetadata } from './features/fileTools/comicTagCleanup/targets.js';
import { resolveFileToolPathAction } from './fileTools.js';

test('context additions keep selected folders and CBZ files while excluding other book formats', () => {
    const folder = { path: '/books/series', isDirectory: true };
    const child = { path: '/books/series/child.cbz' };
    const selected = [folder, child, { path: '/books/other.CBZ' }, { path: '/books/novel.epub' }];
    assert.deepEqual(resolveComicTagCleanupPaths({ type: 'file', file: child }, selected), ['/books/series', '/books/other.CBZ']);
    assert.deepEqual(resolveComicTagCleanupPaths({ type: 'folder', source: 'list', file: folder }, selected), ['/books/series', '/books/other.CBZ']);
    assert.deepEqual(resolveComicTagCleanupPaths({ type: 'file', source: 'detail', file: child }, selected), [child.path]);
    assert.deepEqual(resolveComicTagCleanupPaths({ type: 'file', file: { path: '/books/unselected.cbz' } }, selected), ['/books/unselected.cbz']);
    assert.deepEqual(resolveComicTagCleanupPaths({ type: 'file', file: { path: '/books/novel.epub' } }, selected), []);
    for (const type of ['folder', 'library']) assert.deepEqual(resolveComicTagCleanupPaths({ type, folderPath: '/books/sidebar' }, selected), ['/books/sidebar']);
});

test('tool navigation forwards context folders/files with append mode and deduplicates paths', () => {
    assert.deepEqual(resolveFileToolPathAction({ activeTab: 'tools', action: 'load-paths', toolId: 'comic-tag-cleanup',
        paths: ['/books/series', '/books/other.cbz', '/books/other.cbz'], mode: 'append', source: 'folder' }, null), {
        toolId: 'comic-tag-cleanup', source: 'navigation', request: { paths: ['/books/series', '/books/other.cbz'], mode: 'append', source: 'folder' },
    });
});

test('cleanup updates loaded metadata for saved paths while retaining unrelated drafts and unsuccessful files', () => {
    const item = { filepath: '/books/한글.cbz'.normalize('NFD'), metadata: { Title: 'Unsaved title', Genre: '광고, 유지', Tags: '광고, New draft tag' } };
    const failed = { filepath: '/books/failed.cbz', metadata: { Genre: '광고', Tags: '광고' } };
    const ids = [JSON.stringify(['Genre', '광고']), JSON.stringify(['Tags', '광고'])];
    const [updated, unchanged] = applyComicTagCleanupToMetadata([item, failed], ['/books/한글.cbz'], ids);
    assert.deepEqual(updated.metadata, { Title: 'Unsaved title', Genre: '유지', Tags: 'New draft tag' });
    assert.equal(unchanged, failed);
    assert.equal(item.metadata.Genre, '광고, 유지');
});
