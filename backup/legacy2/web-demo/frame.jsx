import React from 'react';
import { createRoot } from 'react-dom/client';
import { isolateFrame } from './isolation.js';
import { createEvents } from './session.js';
import { createLibrary } from './library.js';
import { loadArt } from './artwork.js';
import { createBatchTools } from './batchTools.js';
import { createWorkshop } from './workshop.js';
import { createEdits, samplePicker } from './edits.js';
import { demoServices } from './services.js';
import { connect } from './bridge.js';
import { createReader, viewerApi } from './reader.js';
import seed from 'virtual:sample-library';
import '../src/styles/global.css';
import './frame.css';

async function mount(host) {
    const { storage, clock } = isolateFrame(host);
    const { initializeMotionPreference } = await import('../src/motionPolicy.js');
    const dispose = initializeMotionPreference();
    window.addEventListener('pagehide', dispose, { once: true });
    const root = createRoot(document.getElementById('root'));
    if (host.reading) {
        Object.defineProperty(window, 'viewerAPI', { value: viewerApi(host) });
        document.head.style.setProperty('display', 'none', 'important');
        const { default: ViewerApp } = await import('../src/ViewerApp.jsx');
        root.render(<ViewerApp />);
        return;
    }
    const events = createEvents();
    const pending = import('../src/App.jsx');
    const art = await loadArt(seed);
    const platform = navigator.platform.startsWith('Mac') ? 'darwin' : 'win32';
    const store = await createLibrary({
        seed, storage, events, art, platform, progress: host.progress,
        pause: () => new Promise(resolve => setTimeout(resolve, 0)),
    });
    const workshop = createWorkshop(store);
    const drafts = new Map();
    const openViewer = createReader(store, host, clock, drafts);
    let editor;
    const epubEditor = async request => {
        const { createAuthoring } = await import('./authoring.js');
        editor ??= createAuthoring(store, host, (path, content, open) => {
            drafts.set(path, content);
            if (open) openViewer(path);
        });
        return editor(request);
    };
    const start = connect(store, host, {
        ...workshop, openViewer,
        operations: {
            ...workshop.operations, ...samplePicker(store, host.notify), ...createEdits(store, workshop),
            ...createBatchTools(store, workshop), ...demoServices(store, host, workshop, seed.pairingImage), epubEditor,
        },
    });
    const { default: App } = await pending;
    root.render(<App />);
    const observer = new MutationObserver(() => {
        if (!document.querySelector('.reading-dashboard')) return;
        observer.disconnect();
        host.ready(start);
    });
    observer.observe(document.body, { subtree: true, childList: true });
    window.addEventListener('pagehide', () => {
        observer.disconnect();
        root.unmount();
        events.clear();
        art.dispose();
        storage.clear();
    }, { once: true });
}

if (window.parent === window || !window.parent.demoFrame) {
    location.replace('./');
} else {
    const host = window.parent.demoFrame(window);
    mount(host).catch(error => {
        console.error(error);
        host.fail?.('초기화 후 다시 시도해 주세요.');
    });
}
