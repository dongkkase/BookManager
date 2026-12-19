import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const srcRoot = path.dirname(fileURLToPath(import.meta.url));
const folderSource = readFileSync(path.join(srcRoot, 'tabs/FolderTab.jsx'), 'utf8');
const folderStyles = readFileSync(path.join(srcRoot, 'styles/FolderTab.css'), 'utf8');
const workspaceStyles = readFileSync(path.join(srcRoot, 'styles/CollectionWorkspace.css'), 'utf8');
const folderSearchInputStart = folderSource.indexOf('const FolderSearchInput');
const folderSearchInputEnd = folderSource.indexOf('function FolderTab');
const folderSearchInputSource = folderSource.slice(
    folderSearchInputStart,
    folderSearchInputEnd,
);

assert.ok(folderSearchInputStart >= 0);
assert.ok(folderSearchInputEnd > folderSearchInputStart);

test('폴더 검색은 위치와 대상에 따라 안내 문구를 바꾸고 가용 너비 안에서 늘어난다', () => {
    assert.match(folderSource, /t\('folder_search_library_ph'\)/);
    assert.match(folderSource, /t\('folder_search_ph'\)/);
    assert.match(folderSource, /t\('folder_search_content_ph'\)/);
    assert.match(folderSource, /placeholder=\{searchPlaceholder\}/);
    assert.match(workspaceStyles, /\.right-toolbar \.right-toolbar-right\s*\{[^}]*max-width:\s*680px;/);
    assert.match(folderStyles, /\.folder-search-control\s*\{[^}]*flex:\s*1 1 0;[^}]*min-width:\s*0;/);
    assert.match(folderStyles, /\.search-input\s*\{[^}]*width:\s*100%;/);
});

test('폴더 검색 placeholder는 비어 있고 문구가 넘칠 때만 자동 슬라이드한다', () => {
    assert.match(folderSource, /const width = viewport\.getBoundingClientRect\(\)\.width/);
    assert.match(folderSource, /Math\.ceil\(textNode\.getBoundingClientRect\(\)\.width\s*-\s*width\)/);
    assert.match(folderSource, /!searchQuery\s*&&\s*<SlidingSearchPlaceholder/);
    assert.match(folderSource, /overflowDistance\s*>\s*0\s*\?\s*'is-overflowing'/);
    assert.match(folderSource, /new ResizeObserver\(scheduleMeasure\)/);
    assert.match(folderSource, /'--search-placeholder-offset':\s*`\$\{-overflowDistance\}px`/);
    assert.match(folderStyles, /\.search-placeholder-viewport\.is-overflowing \.search-placeholder-text\s*\{[\s\S]*?animation:\s*folder-search-placeholder-slide/);
    assert.match(folderStyles, /transform:\s*translateX\(var\(--search-placeholder-offset\)\)/);
    assert.doesNotMatch(folderStyles, /calc\(-1\s*\*\s*var\(--search-placeholder-offset\)\)/);
});

test('슬라이드 placeholder는 입력 접근성과 포인터 동작을 보존한다', () => {
    assert.match(folderSource, /aria-label=\{searchPlaceholder\}/);
    assert.match(folderSource, /aria-hidden="true"/);
    assert.match(folderStyles, /\.search-placeholder-viewport\s*\{[\s\S]*?pointer-events:\s*none;/);
    assert.doesNotMatch(folderStyles, /\.search-placeholder-viewport\.is-overflowing[\s\S]*?animation:\s*none;/);
});

test('폴더 검색은 자동 적용하지 않고 제출 또는 기록 선택으로 실행한다', () => {
    assert.doesNotMatch(folderSource, /FOLDER_SEARCH_DEBOUNCE_MS/);
    assert.doesNotMatch(folderSearchInputSource, /setTimeout/);
    assert.equal(folderSearchInputSource.match(/onApplyQuery\s*\(/g)?.length, 1);
    assert.match(folderSearchInputSource, /onChange=\{event\s*=>\s*\{\s*setSearchQuery\(event\.target\.value\);\s*if \(onLiveQuery\)/);
    assert.match(folderSource, /onLiveQuery=\{isAnnotations \? setAppliedSearchQuery : undefined\}/);
    assert.match(folderSearchInputSource, /if \(!isComposingRef\.current\) onLiveQuery\(event\.target\.value\);/);
    assert.match(folderSearchInputSource, /<form[\s\S]*?className="search-input-wrap"[\s\S]*?role="search"[\s\S]*?onSubmit=\{handleSubmit\}\s*>/);
    assert.match(folderSearchInputSource, /const submitSearch\s*=\s*\(\)\s*=>\s*\{\s*if \(isComposingRef\.current\) return;\s*const inputValue = inputRef\.current\?\.value \?\? searchQuery;\s*executeSearch\(inputValue\.trim\(\)\);\s*\};/);
    assert.match(folderSearchInputSource, /const handleSubmit\s*=\s*event\s*=>\s*\{\s*event\.preventDefault\(\);\s*submitSearch\(\);\s*\};/);
    assert.match(folderSearchInputSource, /type="submit"[\s\S]*?className="search-submit-btn"[\s\S]*?<UiIcon name="Search"/);
    assert.match(folderSource, /searchLabel=\{t\('btn_search'\)\}/);
    assert.match(folderSource, /const \[searchSubmitToken, setSearchSubmitToken\] = useState\(0\);/);
    assert.match(folderSource, /const applySearchQuery = useCallback\(query => \{\s*setAppliedSearchQuery\(query\);\s*setSearchSubmitToken\(token => token \+ 1\);/);
    assert.match(folderSource, /onApplyQuery=\{applySearchQuery\}/);
    assert.match(folderSource, /\[isLibrarySearchActive, libraries, normalizedSearchQuery, searchScope, searchSubmitToken, showToast, t\]/);
});

test('폴더 검색 Enter는 IME 조합을 보호하고 지우기는 즉시 적용한다', () => {
    assert.match(folderSearchInputSource, /const handleKeyDown\s*=\s*event\s*=>\s*\{\s*if \(\s*event\.nativeEvent\?\.isComposing\s*\|\| event\.nativeEvent\?\.keyCode === 229\s*\|\| isComposingRef\.current\s*\) \{\s*if \(event\.key === 'Enter'\) event\.preventDefault\(\);\s*return;/);
    assert.match(folderSearchInputSource, /onKeyDown=\{handleKeyDown\}/);
    assert.match(folderSearchInputSource, /onCompositionStart=\{\(\)\s*=>\s*\{\s*isComposingRef\.current = true;/);
    assert.match(folderSearchInputSource, /onCompositionEnd=\{event\s*=>\s*\{\s*isComposingRef\.current = false;/);
    assert.match(folderSearchInputSource, /type="button"[\s\S]*?className="search-clear-btn"[\s\S]*?onClick=\{clearSearch\}/);
    assert.match(folderSearchInputSource, /const clearSearch[\s\S]*?setSearchQuery\(''\);[\s\S]*?onClearQuery\(\);/);
});

test('왼쪽 돋보기와 오른쪽 단축키·기록은 입력 공간을 침범하지 않는다', () => {
    assert.match(folderSearchInputSource, /className="search-submit-btn"[\s\S]*?className="folder-search-entry"[\s\S]*?<input[\s\S]*?className="search-clear-btn"[\s\S]*?: <kbd className="folder-search-shortcut"[\s\S]*?className="folder-search-history-trigger"/);
    assert.match(folderSource, /shortcutLabel=\{isApplePlatform\(runtimePlatform\) \? '⌘ F' : 'Ctrl F'\}/);
    assert.match(folderStyles, /\.search-input-wrap\s*\{[^}]*display:\s*flex;/);
    assert.match(folderStyles, /\.folder-search-entry\s*\{[^}]*position:\s*relative;[^}]*flex:\s*1 1 0;[^}]*min-width:\s*0;/);
    assert.match(folderStyles, /\.search-placeholder-viewport\s*\{[^}]*position:\s*absolute;/);
});

test('검색 위치와 대상 메뉴, 검색어, 내용 인덱스는 하나의 포커스 테두리를 공유한다', () => {
    const start = folderSource.indexOf('className="folder-search-control"');
    const end = folderSource.indexOf('folder-tag-search-btn', start);
    assert.ok(start >= 0 && end > start);
    const control = folderSource.slice(start, end);
    assert.doesNotMatch(control, /<select\b/);
    assert.equal(control.match(/<ToolbarSelect\b/g)?.length, 2);
    assert.equal(control.match(/menuClassName="folder-search-menu"/g)?.length, 2);
    assert.match(folderSource, /const renderSearchInput = \(placeholder = searchPlaceholder\) => \(\s*<FolderSearchInput/);
    assert.match(control, /browse-search-location[\s\S]*?libraries\.length > 0 && !searchHere[\s\S]*?folder-search-scope[\s\S]*?\{renderSearchInput\(\)\}[\s\S]*?content-index-control[\s\S]*?<UiIcon name="Database"/);
    assert.match(control, /value=\{searchScope\}/);
    assert.match(control, /handleSearchScopeChange\(value\)/);
    assert.match(folderStyles, /\.folder-search-control:is\(:focus-within,[^{]+\{[^}]*border-color:\s*var\(--ui-accent\);[^}]*box-shadow:/);
    assert.match(folderStyles, /\.search-input:focus\s*\{[^}]*outline:\s*none;[^}]*box-shadow:\s*none;/);
});
