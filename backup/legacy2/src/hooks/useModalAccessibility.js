import { useEffect, useRef } from 'react';

const FOCUSABLE = [
    'button', 'input', 'select', 'textarea', 'a[href]', '[tabindex]', '[contenteditable="true"]',
].join(',');
const stack = [];
let previousOverflow;

export function useModalAccessibility(isOpen, onEscape) {
    const dialogRef = useRef(null);
    const escapeRef = useRef(onEscape);

    useEffect(() => {
        escapeRef.current = onEscape;
    }, [onEscape]);

    useEffect(() => {
        if (!isOpen) return undefined;
        const previousFocus = document.activeElement;
        if (!stack.length) {
            previousOverflow = document.body.style.overflow;
            document.body.style.overflow = 'hidden';
        }
        stack.push(dialogRef);
        const isTop = () => stack.at(-1) === dialogRef;
        const focusables = () => [...(dialogRef.current?.querySelectorAll(FOCUSABLE) || [])].filter(item =>
            item.tabIndex >= 0 && !item.matches(':disabled') && !item.closest('[inert]')
            && item.getClientRects().length && getComputedStyle(item).visibility !== 'hidden');
        const frame = window.requestAnimationFrame(() => {
            if (!isTop() || dialogRef.current?.contains(document.activeElement)) return;
            (dialogRef.current?.querySelector('[data-initial-focus]') || focusables()[0] || dialogRef.current)?.focus({ preventScroll: true });
        });

        const handleKeyDown = event => {
            if (!isTop() || !dialogRef.current || event.defaultPrevented || event.isComposing || event.keyCode === 229) return;
            if (event.key === 'Escape') {
                event.preventDefault();
                event.stopPropagation();
                escapeRef.current?.();
                return;
            }
            if (event.key !== 'Tab') return;
            const items = focusables();
            const first = items[0];
            const last = items.at(-1);
            const current = document.activeElement;
            if (!items.includes(current) || current === (event.shiftKey ? first : last)) {
                event.preventDefault();
                ((event.shiftKey ? last : first) || dialogRef.current)?.focus();
            }
        };
        window.addEventListener('keydown', handleKeyDown, true);
        return () => {
            window.cancelAnimationFrame(frame);
            window.removeEventListener('keydown', handleKeyDown, true);
            const restore = isTop();
            stack.splice(stack.indexOf(dialogRef), 1);
            if (!stack.length) document.body.style.overflow = previousOverflow;
            if (restore && previousFocus?.isConnected) previousFocus.focus?.({ preventScroll: true });
        };
    }, [isOpen]);

    return dialogRef;
}
