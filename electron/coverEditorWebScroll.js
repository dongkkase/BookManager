// Runs in an isolated browser world without exposing any app APIs to the page.
export function installCoverEditorWebScrollRecovery() {
    const supportedPage = () => /(^|\.)google\.(com|co\.kr)$/.test(location.hostname)
        && ['/search', '/imgres'].includes(location.pathname);
    if (!supportedPage() || window.__bookmanagerCoverScrollRecovery) return;
    window.__bookmanagerCoverScrollRecovery = true;
    const marker = 'data-bookmanager-scroll-recovery';
    const topProperty = '--bookmanager-scroll-top';
    const repaired = new Set();
    let pendingWheel = null;
    let wheelFrame = null;

    const findScroller = (x, y) => {
        const root = document.scrollingElement;
        const chain = [];
        let locked = null;
        for (let element = document.elementFromPoint(x, y); element; element = element.parentElement) {
            chain.push(element);
            if (element === root) continue;
            const rect = element.getBoundingClientRect();
            if (rect.width <= 0 || rect.height <= 0) continue;
            const style = getComputedStyle(element);
            const overflowing = element.scrollHeight > element.clientHeight + 1;
            if (overflowing && /^(auto|scroll)$/.test(style.overflowY)) {
                return { element, chain, locked: false };
            }
            const large = rect.width >= Math.min(180, innerWidth / 2) && rect.height >= Math.min(120, innerHeight / 2);
            const availableHeight = innerHeight - Math.max(0, rect.top);
            const oversized = style.position === 'fixed' && rect.top >= 0 && rect.height > availableHeight + 1;
            if (!locked && large && (overflowing && /^(hidden|clip)$/.test(style.overflowY) || oversized)) {
                locked = { element, locked: true, height: oversized ? availableHeight : null, top: rect.top };
            }
        }
        if (locked) return { ...locked, chain };
        if (root && root.scrollHeight > root.clientHeight + 1) {
            return { element: root, chain, locked: /^(hidden|clip)$/.test(getComputedStyle(root).overflowY) };
        }
        return null;
    };

    const recover = choice => {
        if (!choice?.element.isConnected) return;
        for (const element of repaired) {
            if (element === choice.element) continue;
            element.removeAttribute(marker);
            element.style.removeProperty(topProperty);
            repaired.delete(element);
        }
        if (choice.locked) {
            if (choice.height > 0) choice.element.style.setProperty(topProperty, `${choice.top}px`);
            choice.element.setAttribute(marker, choice.height > 0 ? 'bounded' : '');
            repaired.add(choice.element);
        }
    };

    document.addEventListener('click', event => {
        if (!supportedPage()) return;
        pendingWheel = null;
        const x = Math.max(1, Math.min(innerWidth - 1, event.clientX));
        const y = Math.max(1, Math.min(innerHeight - 1, event.clientY));
        requestAnimationFrame(() => requestAnimationFrame(() => recover(findScroller(x, y))));
    }, true);

    document.addEventListener('wheel', event => {
        if (!supportedPage() || event.ctrlKey || event.metaKey || event.shiftKey || !event.deltaY
            || Math.abs(event.deltaX) > Math.abs(event.deltaY)
            || event.target?.closest?.('input, textarea, select, [contenteditable="true"]')) return;
        const choice = findScroller(event.clientX, event.clientY);
        if (!choice) return;
        const element = choice.element;
        const delta = event.deltaY * (event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? element.clientHeight : 1);
        const maxScroll = element.scrollHeight - (choice.height || element.clientHeight);
        if (delta < 0 ? element.scrollTop <= 0 : element.scrollTop >= maxScroll - 1) return;
        if (pendingWheel?.choice.element === element) pendingWheel.delta += delta;
        else pendingWheel = { choice, delta, positions: choice.chain.map(node => [node, node.scrollTop]), windowY: scrollY };
        if (wheelFrame !== null) return;
        wheelFrame = requestAnimationFrame(() => {
            wheelFrame = requestAnimationFrame(() => {
                wheelFrame = null;
                const pending = pendingWheel;
                pendingWheel = null;
                if (!pending || !pending.choice.element.isConnected || document.hidden || !supportedPage()
                    || pending.windowY !== scrollY || pending.positions.some(([node, top]) => node.scrollTop !== top)) return;
                recover(pending.choice);
                pending.choice.element.scrollTop += pending.delta;
            });
        });
    }, { capture: true, passive: true });
    document.addEventListener('visibilitychange', () => { pendingWheel = null; });
}
