import assert from 'node:assert/strict';
import test from 'node:test';
import { resolveComicTagCleanupPaths, applyComicTagCleanupToMetadata, applyComicTagAdditionToMetadata } from './features/fileTools/comicTagCleanup/targets.js';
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
    assert.equal(resolveFileToolPathAction({ activeTab: 'tools', action: 'load-paths', toolId: 'comic-tag-add', paths: ['/books/one.cbz'] }).toolId, 'comic-tag-add');
    assert.deepEqual(resolveFileToolPathAction({ activeTab: 'tools', action: 'load-paths', toolId: 'comic-tag-cleanup',
        paths: ['/books/series', '/books/other.cbz', '/books/other.cbz'], mode: 'append', source: 'folder' }, null), {
        toolId: 'comic-tag-cleanup', source: 'navigation', request: { paths: ['/books/series', '/books/other.cbz'], mode: 'append', source: 'folder' },
    });
});

test('addition updates saved metadata without replacing unrelated or conflicting drafts', () => {
    const items = [
        { filepath: '/one.cbz', metadata: { Title: 'Draft title', Tags: 'Draft', Volume: '99', Count: '5' } },
        { filepath: '/two.cbz', metadata: { Tags: 'Keep', Volume: '1' } },
    ];
    const results = [
        { path: '/one.cbz', status: 'saved', before: { Tags: 'Old', Volume: '1', Count: '5' }, changes: { Tags: 'Old, 완결', Volume: '2', Count: '10' } },
        { path: '/two.cbz', status: 'error', changes: { Tags: 'bad' } },
    ];
    const updated = applyComicTagAdditionToMetadata(items, results);
    assert.deepEqual(updated[0].metadata, { Title: 'Draft title', Tags: 'Draft, 완결', Volume: '99', Count: '10' });
    assert.equal(updated[1], items[1]);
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
