import React, { useId, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { dropdownVerticalPlacement } from '../interactionPolicy';
import { UiIcon } from './UiIcon';
import '../styles/MenuSurface.css';
import '../styles/ToolbarDropdown.css';

function isDropdown(target) {
    return target instanceof HTMLSelectElement && !target.multiple && target.size <= 1
        && !target.matches(':disabled') && target.options.length > 0;
}

function placeMenu(menu, select) {
    const rect = select.getBoundingClientRect();
    const margin = 8;
    const gap = 4;
    const width = window.innerWidth - 2 * margin;
    menu.style.minWidth = Math.min(width, Math.max(146, rect.width)) + 'px';
    menu.style.maxWidth = Math.min(width, Number(select.dataset.menuMaxWidth) || width) + 'px';
    menu.showPopover();
    const up = dropdownVerticalPlacement(rect, menu.offsetHeight + gap + margin, window.innerHeight) === 'up';
    const available = (up ? rect.top : window.innerHeight - rect.bottom) - gap - margin;
    menu.style.maxHeight = Math.min(420, Math.max(0, available)) + 'px';
    menu.style.left = Math.max(margin, Math.min(rect.left, window.innerWidth - menu.offsetWidth - margin)) + 'px';
    menu.style.top = (up ? rect.top - gap - menu.offsetHeight : rect.bottom + gap) + 'px';
    menu.style.transformOrigin = up ? 'bottom left' : 'top left';
    return rect;
}

function SelectOptions({ select, close, menuKey }) {
    const id = useId();
    const menu = useRef(null);
    const options = useMemo(() => Array.from(select.options).filter(option => !option.closest('[hidden]')), [select]);
    const enabled = useMemo(() => options.filter(option => !option.matches(':disabled')), [options]);
    const typeahead = useRef({ text: '', time: 0 });
    const [current, setCurrent] = useState(() => enabled.find(option => option.selected) || enabled[0]);

    const choose = option => {
        close();
        if (!isDropdown(select) || !option || option.matches(':disabled') || option.index === select.selectedIndex) return;
        select.selectedIndex = option.index;
        select.dispatchEvent(new Event('input', { bubbles: true }));
        select.dispatchEvent(new Event('change', { bubbles: true }));
    };

    useLayoutEffect(() => {
        const popup = menu.current;
        const anchor = placeMenu(popup, select);
        select.setAttribute('aria-expanded', 'true');
        select.setAttribute('aria-controls', id);
        const outside = event => {
            if (!popup.contains(event.target) && event.target !== select) close();
        };
        const scroll = event => {
            if (!event.target.contains?.(select)) return;
            // 포커스 보정으로 이미 이동한 뒤 메뉴를 열면 이전 스크롤 이벤트가 뒤늦게 도착한다.
            const current = select.getBoundingClientRect();
            if (current.top !== anchor.top || current.left !== anchor.left) close();
        };
        const changes = new MutationObserver(close);
        changes.observe(select, { childList: true, subtree: true, attributeFilter: ['hidden', 'disabled', 'label', 'value'] });
        select.addEventListener('blur', close);
        window.addEventListener('blur', close);
        window.addEventListener('resize', close);
        document.addEventListener('pointerdown', outside, true);
        document.addEventListener('scroll', scroll, true);
        return () => {
            changes.disconnect();
            select.removeEventListener('blur', close);
            window.removeEventListener('blur', close);
            window.removeEventListener('resize', close);
            document.removeEventListener('pointerdown', outside, true);
            document.removeEventListener('scroll', scroll, true);
            select.removeAttribute('aria-expanded');
            select.removeAttribute('aria-controls');
            select.removeAttribute('aria-activedescendant');
            if (popup.matches(':popover-open')) popup.hidePopover();
        };
    }, [select, id, close]);

    useLayoutEffect(() => {
        const row = menu.current.querySelector('[data-current="true"]');
        if (!row) return;
        select.setAttribute('aria-activedescendant', row.id);
        row.scrollIntoView({ block: 'nearest' });
    }, [current, select]);

    useLayoutEffect(() => {
        menuKey.current = event => {
            if (event.target !== select || event.key === 'Tab') return close();
            if (event.metaKey || event.ctrlKey || event.isComposing) return;
            event.preventDefault();
            event.stopImmediatePropagation();
            if (event.key === 'Escape' || event.key === 'F4' || (event.altKey && event.key === 'ArrowUp')) return close();
            if (event.key === 'Enter' || event.key === ' ') return choose(current);
            if (!enabled.length) return;
            const index = enabled.indexOf(current);
            const last = enabled.length - 1;
            const target = {
                ArrowUp: index - 1, ArrowDown: index + 1, Home: 0, End: last,
                PageUp: index - 8, PageDown: index + 8,
            }[event.key];
            if (target != null) {
                setCurrent(enabled[Math.min(last, Math.max(0, target))]);
            } else if (event.key.length === 1) {
                const { text, time } = typeahead.current;
                const prefix = (event.timeStamp - time < 800 ? text : '') + event.key.toLocaleLowerCase();
                typeahead.current = { text: prefix, time: event.timeStamp };
                const match = enabled.find(option => option.label.toLocaleLowerCase().startsWith(prefix));
                if (match) setCurrent(match);
            }
        };
        return () => { menuKey.current = null; };
    });

    return createPortal(
        <div popover="manual" id={id} role="listbox" ref={menu} className="dropdown-menu folder-toolbar-menu select-popup bm-native-menu-surface"
            aria-label={select.getAttribute('aria-label') || select.title || undefined}
            onMouseDown={event => event.preventDefault()}>
            {options.map((option, index) => {
                const group = option.closest('optgroup');
                const disabled = option.matches(':disabled');
                return (
                    <React.Fragment key={option.index}>
                        {group && options[index - 1]?.parentElement !== group && <div className="folder-list-menu-title">{group.label}</div>}
                        <div id={id + '-' + option.index} role="option" className="dropdown-item"
                            aria-selected={option.selected} aria-disabled={disabled} data-current={current === option}
                            onClick={() => !disabled && choose(option)}>
                            <span className="check-mark">{option.selected && <UiIcon name="Check" size={14} />}</span>
                            <span className="dropdown-item-label">{option.label}</span>
                        </div>
                    </React.Fragment>
                );
            })}
        </div>,
        select.closest('dialog[open]') || document.body
    );
}

// Keep the native field for forms, focus and change handlers. Only replace the OS popup.
export function SelectMenuLayer() {
    const [select, setSelect] = useState(null);
    const menuKey = useRef(null);
    const close = React.useCallback(() => setSelect(null), []);
    useLayoutEffect(() => {
        if (!HTMLElement.prototype.showPopover) return;
        // Keep one capture listener ahead of dialog shortcuts, including after the menu opens.
        const open = event => {
            if (event.type === 'keydown' && menuKey.current) return menuKey.current(event);
            const field = event.target;
            if (event.defaultPrevented || !isDropdown(field)) return;
            if (event.type === 'keydown') {
                if (event.ctrlKey || event.metaKey || event.isComposing
                    || !['ArrowDown', 'ArrowUp', 'Enter', ' ', 'F4'].includes(event.key)) return;
                event.stopImmediatePropagation();
            } else if (event.button !== 0 || (event.type === 'click' && event.detail !== 0)) {
                return;
            }
            event.preventDefault();
            field.focus({ preventScroll: true });
            setSelect(previous => previous === field ? null : field);
        };
        window.addEventListener('keydown', open, true);
        document.addEventListener('mousedown', open, true);
        document.addEventListener('click', open, true);
        return () => {
            window.removeEventListener('keydown', open, true);
            document.removeEventListener('mousedown', open, true);
            document.removeEventListener('click', open, true);
        };
    }, []);
    return select && <SelectOptions select={select} close={close} menuKey={menuKey} />;
}
