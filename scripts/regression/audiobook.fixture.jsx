import React from 'react';
import { createRoot } from 'react-dom/client';
import AudiobookViewer from '../../src/components/viewer/AudiobookViewer';
import { AudiobookMiniPlayer } from '../../src/components/AudiobookMiniPlayer';
import { reduceAudioMiniPlayerState } from '../../src/audioMiniPlayerState';
import '../../src/styles/global.css';
import '../../src/styles/App.css';
import '../../src/styles/AppAppearance.css';
import '../../src/styles/viewer.css';
import { check, click, fill, find, press, until, wait } from './rendererActions';

function silentTrack(seconds) {
    const size = 8000 * seconds;
    const buffer = new ArrayBuffer(size + 44);
    const header = new DataView(buffer);
    const bytes = new Uint8Array(buffer);
    const put = (offset, text) => bytes.set(new TextEncoder().encode(text), offset);
    put(0, 'RIFF');
    header.setUint32(4, size + 36, true);
    put(8, 'WAVEfmt ');
    header.setUint32(16, 16, true);
    for (const [offset, value] of [[20, 1], [22, 1], [32, 1], [34, 8]]) header.setUint16(offset, value, true);
    header.setUint32(24, 8000, true);
    header.setUint32(28, 8000, true);
    put(36, 'data');
    header.setUint32(40, size, true);
    bytes.fill(128, 44);
    return URL.createObjectURL(new Blob([buffer], { type: 'audio/wav' }));
}

async function checkMiniCover() {
    const canvas = document.createElement('canvas');
    canvas.width = 610;
    canvas.height = 900;
    const root = createRoot(find('#root'));
    let state = null;
    const show = event => {
        state = reduceAudioMiniPlayerState(state, event);
        root.render(<AudiobookMiniPlayer state={state} />);
    };
    const image = () => find('.app-audio-mini-cover img');
    show({ type: 'show', sessionId: 'one', artwork: canvas.toDataURL(), duration: 180 });
    await until(() => image()?.src.startsWith('blob:') && image().complete, 'resampled mini cover');
    const cover = image();
    const frame = cover.parentElement;
    check(cover.width === frame.clientWidth && cover.height === frame.clientHeight, 'portrait cover must fit the mini frame');
    let changes = 0;
    const observer = new MutationObserver(entries => { changes += entries.length; });
    observer.observe(frame, { subtree: true, childList: true, attributes: true, attributeFilter: ['src'] });
    for (let index = 1; index <= 5; index++) {
        show({ type: 'playback', sessionId: 'one', currentTime: index, playing: index !== 3 });
        await wait(100);
    }
    observer.disconnect();
    check(find('.app-audio-mini-time').textContent === '0:05 / 3:00', 'mini playback progressed');
    check(image() === cover && changes === 0, 'mini cover must not reload during playback');
    show({ type: 'track', sessionId: 'two', artwork: '' });
    await until(() => !image() && find('.app-audio-mini-cover .cover-placeholder-image'), 'track without artwork');
    canvas.width = 900;
    canvas.height = 600;
    show({ type: 'track', sessionId: 'two', artwork: canvas.toDataURL() });
    await until(() => image()?.src.startsWith('blob:') && image().naturalWidth > image().naturalHeight, 'updated mini cover');
    root.unmount();
}

window.runTest = async () => {
    const root = createRoot(find('#root'));
    const session = {
        id: 'voice', type: 'audio', filePath: '/demo/voice.wav', fileName: 'voice.wav',
        adjacent: { hasPrevious: true, hasNext: true },
    };
    const paths = { current: ['/demo'] };
    const documentUrl = silentTrack(100);
    let deliver;
    let command;
    let refresh;
    let closed = 0;
    let loaded = 0;
    const opened = [];
    const moved = [];
    const tracks = [];
    const playback = [];
    const states = [];
    window.viewerAPI = {
        getAudioData: async () => {
            loaded++;
            return { documentUrl, metadata: { title: '오디오북' } };
        },
        listAudioQueue: () => new Promise(resolve => { deliver = resolve; }),
        getReadiveReadingState: async () => ({ positionSeconds: 13, updatedAt: Date.now() }),
        saveReadingState: async (id, state) => states.push([id, state.positionSeconds]),
        publishAudioMiniTrack: data => tracks.push(data),
        publishAudioMiniPlayback: data => playback.push(data),
        onAudioMiniPlayerCommand: callback => { command = callback; return () => { command = null; }; },
        onAudioMetadataRefresh: callback => { refresh = callback; return () => { refresh = null; }; },
    };
    const render = (language = 'ko') => root.render(
        <AudiobookViewer
            session={session}
            language={language}
            readingLibraryPathsRef={paths}
            onMoveAdjacent={direction => { moved.push(direction); return true; }}
            onOpenQueueItem={name => opened.push(name)}
            onClose={() => closed++}
        />,
    );
    const hotkey = (key, code) => press(document.body, key, { code });
    const current = () => find('audio');
    render();
    await until(() => current()?.currentTime === 13 && current()?.duration === 100, 'Readive resume during delayed queue');
    const audio = current();
    const items = Array.from({ length: 5000 }, (_, index) => ({
        index, fileName: `${index}.wav`, extension: '.wav', current: index === 4123,
    }));
    deliver({ items, currentIndex: 4123 });
    const list = await until(() => find('.audiobook-queue-list'), 'queue');
    await until(() => find('.audiobook-queue-item.is-current')?.title === '4123.wav', 'reveal');
    check(list.children.length < 50 && list.scrollTop > 150000, 'queue window');
    list.focus();
    press(list, 'End');
    await until(() => find('[aria-selected="true"]')?.title === '4999.wav', 'end');
    press(list, 'Enter');
    await until(() => opened[0] === '4999.wav', 'queue action');
    check(closed === 0 && moved.length === 0, 'one action');
    await click('.audiobook-toolbar-button[title="재생목록"]');
    await until(() => find('dialog .audiobook-queue-item.is-current')?.title === '4123.wav', 'expanded list reveal');
    press(document.activeElement, 'Escape');
    await until(() => !find('dialog[open]'), 'close playlist');
    render('ja');
    await until(() => find('.audiobook-viewer[lang=ja]'), 'language');
    render();
    await wait();
    check(loaded === 1 && current() === audio && audio.currentTime === 13, 'language preserves playing session');
    command({ type: 'seek', sessionId: 'another', positionSeconds: 80 });
    check(audio.currentTime === 13, 'ignore other session');
    hotkey('ArrowRight');
    check(audio.currentTime === 43, 'forward');
    hotkey('ArrowLeft');
    check(audio.currentTime === 28, 'rewind');
    hotkey('b');
    hotkey('b');
    await wait();
    command({ type: 'seek', positionSeconds: 2 });
    await wait();
    hotkey('b');
    await until(() => document.querySelectorAll('.audiobook-mark').length === 2, 'deduplicate bookmarks');
    const control = title => `.audiobook-toolbar-button[title="${title}"]`;
    const dismiss = async () => {
        press(document.activeElement, 'Escape');
        await until(() => !find('dialog[open]'), 'close dialog');
        check(!closed, 'Escape belongs to dialog');
    };
    await click(control('북마크'));
    check(find('dialog time').textContent === '0:02', 'sorted bookmarks');
    await click('.audiobook-bookmark-list button:last-child');
    check(find('dialog time').textContent === '0:28', 'delete one');
    await click('.audiobook-bookmark-list button');
    check(audio.currentTime === 28, 'bookmark seek');
    await dismiss();
    find(control('재생 설정')).focus();
    await click(control('재생 설정'));
    await fill('dialog select', '5');
    await fill('dialog [aria-label="재생 속도"]', '1.5');
    await fill('dialog [aria-label="음량"]', '0.4');
    await click('.audiobook-sleep-options button:nth-child(2)');
    await dismiss();
    check(document.activeElement === find(control('재생 설정')), 'focus return');
    check(audio.playbackRate === 1.5 && audio.volume === 0.4, 'shared playback settings');
    hotkey('ArrowLeft');
    check(audio.currentTime === 23, 'configured rewind');
    command({ type: 'play', sessionId: 'voice' });
    await until(() => !audio.paused && playback.at(-1)?.playing, 'mini play');
    refresh({ sessionId: session.id, audioData: { documentUrl: '/unused', metadata: { title: '바뀐 표지' } } });
    await until(() => tracks.at(-1)?.title === '바뀐 표지', 'artwork update');
    check(current() === audio && audio.src === documentUrl && !audio.paused, 'metadata keeps playing');
    command({ type: 'pause' });
    await until(() => audio.paused && !playback.at(-1)?.playing, 'mini pause');
    audio.dispatchEvent(new Event('ended'));
    await wait();
    check(moved.length === 0 && !find('.audiobook-sleep-status'), 'sleep timer overrides continuous playback');
    audio.dispatchEvent(new Event('ended'));
    await wait();
    check(moved.length === 1 && moved[0] === 1, 'continue to next track');
    hotkey('Escape');
    check(closed === 1 && states.some(([id, time]) => id === 'voice' && time === 28), 'save and hand off');
    root.unmount();
    check(!command && !refresh, 'cleanup subscriptions');
    URL.revokeObjectURL(documentUrl);
    await checkMiniCover();
};
