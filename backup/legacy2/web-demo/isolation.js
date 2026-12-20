import { memoryStorage } from './session.js';

const blockedInput = 'input[type="file"],input[type="password"],.settings-secret-row input,#webdav-password,#webdav-id,input[id^="settings-secret-"],[autocomplete*="password"]';

// Frames own their storage and clock. Never clear or enumerate the host browser's storage.
export function isolateFrame(host) {
    const storage = host.storage || memoryStorage();
    Object.defineProperties(window, {
        localStorage: { value: storage },
        sessionStorage: { value: memoryStorage() },
        // Browser voices may use online services. Do not enumerate system voices or send selected text.
        speechSynthesis: { value: undefined },
        open: { value: () => { host.notify('외부 링크는 데모에서 열 수 없습니다.'); return null; } },
    });
    const realDate = window.Date;
    const origin = realDate.now();
    const start = new realDate(2026, 11, 17, 16, 30).getTime();
    const clock = host.clock || (() => start + realDate.now() - origin);
    window.Date = class DemoDate extends realDate {
        constructor(...args) { super(...(args.length ? args : [clock()])); }
        static now() { return clock(); }
    };
    let clipboard = '';
    Object.defineProperty(navigator, 'clipboard', { value: {
        writeText: async text => { clipboard = String(text); host.notify('데모 안의 임시 클립보드에 복사했습니다.'); },
        readText: async () => clipboard,
    } });
    const guard = event => {
        const element = event.target?.closest?.('a, input[type="file"]');
        if (!element) return;
        if (element.tagName === 'A' && !element.download && (!element.href || element.getAttribute('href')?.startsWith('#'))) return;
        event.preventDefault();
        event.stopImmediatePropagation();
        host.notify('웹 데모는 예시 자료만 열 수 있습니다.');
    };
    for (const type of ['click', 'auxclick']) document.addEventListener(type, guard, true);
    for (const type of ['drop', 'dragenter', 'dragover', 'paste']) {
        window.addEventListener(type, event => {
            const transfer = event.dataTransfer || event.clipboardData;
            if (!transfer || ![...transfer.types].includes('Files')) return;
            event.stopImmediatePropagation();
            event.preventDefault();
            if (type === 'drop' || type === 'paste') host.notify('실제 파일을 가져오지 않습니다. 예시 도서를 선택해 주세요.');
        }, true);
    }
    const protect = input => {
        if (!input.disabled) input.disabled = true;
        input.autocomplete = 'off';
        input.placeholder = '데모에서는 입력할 수 없습니다';
        input.title = input.placeholder;
    };
    const disableSecrets = new MutationObserver(entries => {
        for (const entry of entries) {
            if (entry.type === 'attributes') {
                if (entry.target.matches(blockedInput)) protect(entry.target);
                continue;
            }
            for (const node of entry.addedNodes) {
                if (!(node instanceof Element)) continue;
                if (node.matches(blockedInput)) protect(node);
                else if (node.childElementCount) node.querySelectorAll(blockedInput).forEach(protect);
            }
        }
    });
    disableSecrets.observe(document.body, { subtree: true, childList: true, attributeFilter: ['disabled', 'type'] });
    window.addEventListener('pagehide', () => disableSecrets.disconnect(), { once: true });
    return { storage, clock };
}

export function messageBox({ title, message, type, buttons, defaultChoice, choices }) {
    return new Promise(resolve => {
        const dialog = document.createElement('dialog');
        dialog.className = 'sample-message';
        const heading = document.createElement('h2');
        heading.textContent = title || 'BookManager';
        const text = document.createElement('p');
        text.textContent = message;
        const row = document.createElement('div');
        dialog.append(heading, text, row);
        const question = type === 'question' || String(buttons).includes('yes');
        const options = choices || (question ? [['no', '아니요'], ['yes', '예']] : [['ok', '확인']]);
        const fallback = options[0][0];
        for (const [value, label] of options) {
            const button = document.createElement('button');
            button.type = 'button';
            button.textContent = label;
            button.autofocus = value === (defaultChoice || fallback);
            button.onclick = () => dialog.close(value);
            row.append(button);
        }
        dialog.onclose = () => {
            dialog.remove();
            resolve(dialog.returnValue || fallback);
        };
        document.body.append(dialog);
        dialog.showModal();
    });
}
