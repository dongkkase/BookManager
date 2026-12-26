// This renderer only receives the three chapters of the bundled typography sample.
import React from 'react';
import { createRoot } from 'react-dom/client';
import EpubOriginalDocument from '../backup/legacy2/src/components/viewer/EpubOriginalDocument.jsx';

const reader = createRoot(document.getElementById('reader'));
const nextFrame = () => new Promise(resolve => requestAnimationFrame(resolve));
const segments = new Intl.Segmenter('ko', { granularity: 'grapheme' });
const clean = text => text.normalize('NFC').replace(/[\s\u200b\u00ad\ufeff]/gu, '');
let key = 0;

function measure(doc, count, pad) {
    const width = doc.documentElement.clientWidth;
    const geometry = rect => {
        const page = Math.max(0, Math.min(count - 1, Math.floor((rect.left + 0.5) / width)));
        return [page, rect.left - page * width + pad, rect.top + pad, rect.width, rect.height];
    };
    const runs = [];
    const probes = [];
    const styles = [];
    const range = doc.createRange();
    const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT);
    const css = element => doc.defaultView.getComputedStyle(element);
    window.sampleNodes = [];
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        const text = node.nodeValue;
        const parent = node.parentElement;
        if (!clean(text) || parent.closest('script,style,rt,rp,svg,[hidden]')) continue;
        const style = css(parent);
        const size = parseFloat(style.fontSize);
        if (!size || style.visibility !== 'visible') continue;
        const id = styles.push([style.fontFamily, size]) - 1;
        let current;
        for (const { index, segment } of segments.segment(text)) {
            const part = clean(segment);
            if (!part) continue;
            range.setStart(node, index);
            range.setEnd(node, index + segment.length);
            const rect = range.getClientRects()[0];
            if (!rect?.height || !rect.width) continue;
            const [page, x, y, w, h] = geometry(rect);
            if (current && current[0] === page && Math.abs(current[2] - y) < 0.125) {
                current[3] = Math.max(current[3], x + w - current[1]);
                current[6] += part;
            } else {
                current = [page, x, y, w, h, id, part];
                runs.push(current);
            }
        }
        if (current && !parent.childElementCount && /[가-힣]{2}/.test(text) && clean(text).length >= 5) {
            window.sampleNodes.push(parent);
            probes.push({ text: clean(text), size });
        }
    }
    const images = [...doc.body.querySelectorAll('img')].map(img => {
        if (!img.naturalWidth) throw Error('예제 삽화를 불러오지 못했습니다.');
        return geometry(img.getBoundingClientRect());
    });
    return { count, runs, styles, probes, images };
}

window.readSample = async (chapter, width, height, padding) => {
    const layout = await new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(Error('기존 EPUB 뷰어가 응답하지 않습니다.')), 30000);
        reader.render(<EpubOriginalDocument key={++key} chapter={chapter} pageSize={{ width, height }}
            pageOffset={0} mode="page" scale={1} mediaActive={false}
            appearance={{ horizontalPadding: padding, verticalPadding: padding, theme: null }}
            onReady={result => { clearTimeout(timer); resolve(result); }} />);
    });
    const doc = document.querySelector('iframe').contentDocument;
    await doc.fonts.ready;
    await nextFrame();
    await nextFrame();
    const pages = measure(doc, layout.pageCount, padding);
    return { ...pages, textUnits: layout.textByPage.map(text => text.length) };
};
