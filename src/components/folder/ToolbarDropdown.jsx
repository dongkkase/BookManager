import React, { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { dropdownVerticalPlacement } from '../../interactionPolicy';
import { UiIcon } from '../UiIcon.jsx';
import { FaIcon } from '../FaIcon';
import MenuSurface from '../MenuSurface';
import '../../styles/ToolbarDropdown.css';

const OPEN_EVENT = 'bookmanager-toolbar-dropdown-open';

function menuItems(menu) {
    return Array.from(menu?.querySelectorAll('button:not(:disabled)') || [])
        .filter(item => item.getAttribute('aria-disabled') !== 'true');
}

function focusMenuItem(menu, item) {
    if (!menu || !item) return;
    item.focus({ preventScroll: true });
    const menuRect = menu.getBoundingClientRect();
    const itemRect = item.getBoundingClientRect();
    if (itemRect.top < menuRect.top) menu.scrollTop -= menuRect.top - itemRect.top;
    else if (itemRect.bottom > menuRect.bottom) menu.scrollTop += itemRect.bottom - menuRect.bottom;
}

export function ToolbarDropdown({
    triggerId,
    buttonClassName = '',
    buttonLabel,
    icon,
    iconOnly = false,
    tooltip,
    trailingIcon,
    busy,
    chevron = icon,
    menuColumns = 1,
    displayLabel,
    children,
    open,
    setOpen,
    menuClassName = '',
    menuTitle = '',
    align = 'start',
    ariaLabel,
    value,
    className = '',
    disabled = false,
}) {
    const id = useId();
    const triggerRef = useRef(null);
    const menuRef = useRef(null);
    const setOpenRef = useRef(setOpen);
    const openRef = useRef(open);
    const initialFocusRef = useRef('selected');
    const wasOpenRef = useRef(false);
    const [position, setPosition] = useState({ placement: 'down', left: 0, top: 0 });
    const isOpen = Boolean(open) && !disabled;
    const label = String(buttonLabel || '').replace(/\s*▼\s*$/u, '');
    const heading = menuTitle.replace(/\s*▼\s*$/u, '');
    const listMenu = Boolean(heading || iconOnly);
    setOpenRef.current = setOpen;
    openRef.current = isOpen;

    const updateOpen = useCallback(nextOpen => setOpenRef.current(nextOpen), []);
    const closeAndFocus = useCallback(() => {
        updateOpen(false);
        triggerRef.current?.focus({ preventScroll: true });
    }, [updateOpen]);

    useEffect(() => {
        const closeOtherMenu = event => {
            if (event.detail !== id && openRef.current) updateOpen(false);
        };
        document.addEventListener(OPEN_EVENT, closeOtherMenu);
        return () => document.removeEventListener(OPEN_EVENT, closeOtherMenu);
    }, [id, updateOpen]);

    useEffect(() => {
        if (!isOpen) return undefined;
        const closeOutside = event => {
            if (!triggerRef.current?.contains(event.target) && !menuRef.current?.contains(event.target)) {
                updateOpen(false);
            }
        };
        const closeOnScroll = event => {
            if (menuRef.current?.contains(event.target)) return;
            // Filtering and changing sort direction can scroll the results without moving their toolbar.
            if (listMenu && !event.target.contains?.(triggerRef.current)) return;
            updateOpen(false);
        };
        const closeOnResize = () => updateOpen(false);
        const handleEscape = event => {
            if (event.key !== 'Escape') return;
            event.preventDefault();
            event.stopPropagation();
            closeAndFocus();
        };
        document.addEventListener('pointerdown', closeOutside);
        document.addEventListener('scroll', closeOnScroll, true);
        document.addEventListener('keydown', handleEscape, true);
        window.addEventListener('resize', closeOnResize);
        return () => {
            document.removeEventListener('pointerdown', closeOutside);
            document.removeEventListener('scroll', closeOnScroll, true);
            document.removeEventListener('keydown', handleEscape, true);
            window.removeEventListener('resize', closeOnResize);
        };
    }, [closeAndFocus, isOpen, listMenu, updateOpen]);

    useLayoutEffect(() => {
        if (!isOpen) {
            if (wasOpenRef.current && menuRef.current?.contains(document.activeElement)) {
                triggerRef.current?.focus({ preventScroll: true });
            }
            wasOpenRef.current = false;
            return;
        }
        wasOpenRef.current = true;
        const trigger = triggerRef.current;
        const menu = menuRef.current;
        if (!trigger || !menu) return;
        document.dispatchEvent(new CustomEvent(OPEN_EVENT, { detail: id }));
        const triggerRect = trigger.getBoundingClientRect();
        const panelRect = trigger.closest('.folder-right-panel')?.getBoundingClientRect();
        const minLeft = Math.max(8, (panelRect?.left ?? 0) + 8);
        const maxRight = Math.min(window.innerWidth - 8, (panelRect?.right ?? window.innerWidth) - 8);
        const maxWidth = Math.max(0, maxRight - minLeft);
        const gap = listMenu ? 6 : 3;
        const minWidth = Math.min(Math.max(triggerRect.width, listMenu ? 172 : 0), maxWidth);
        menu.style.maxWidth = `${maxWidth}px`;
        menu.style.minWidth = `${minWidth}px`;
        menu.style.maxHeight = `${Math.max(0, window.innerHeight - 16)}px`;
        const placement = dropdownVerticalPlacement(triggerRect, menu.offsetHeight + gap + 8, window.innerHeight);
        const maxHeight = Math.max(0, placement === 'up'
            ? triggerRect.top - gap - 8
            : window.innerHeight - triggerRect.bottom - gap - 8);
        menu.style.maxHeight = `${maxHeight}px`;
        const anchorLeft = align === 'end' ? triggerRect.right - menu.offsetWidth : triggerRect.left;
        const left = Math.max(minLeft, Math.min(anchorLeft, maxRight - menu.offsetWidth));
        const top = placement === 'up'
            ? Math.max(8, triggerRect.top - menu.offsetHeight - gap)
            : triggerRect.bottom + gap;
        setPosition({ placement, left, top, maxWidth, minWidth, maxHeight });
        const items = menuItems(menu);
        const selected = items.find(item => item.getAttribute('aria-checked') === 'true' || item.classList.contains('active'));
        const initial = initialFocusRef.current === 'last' ? items.at(-1)
            : initialFocusRef.current === 'first' ? items[0] : selected || items[0];
        focusMenuItem(menu, initial);
        initialFocusRef.current = 'selected';
    }, [align, id, isOpen, listMenu]);

    useEffect(() => {
        if (disabled && open) updateOpen(false);
    }, [disabled, open, updateOpen]);

    const handleTriggerKeyDown = event => {
        if (event.key === 'Enter' || event.key === ' ') {
            event.stopPropagation();
            return;
        }
        if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
        event.preventDefault();
        event.stopPropagation();
        initialFocusRef.current = event.key === 'ArrowUp' ? 'last' : 'first';
        if (isOpen) {
            const items = menuItems(menuRef.current);
            focusMenuItem(menuRef.current, event.key === 'ArrowUp' ? items.at(-1) : items[0]);
        } else updateOpen(true);
    };

    const handleMenuKeyDown = event => {
        event.stopPropagation();
        if (event.key === 'Tab') {
            closeAndFocus();
            return;
        }
        const items = menuItems(menuRef.current);
        const current = items.indexOf(document.activeElement);
        let next;
        if (menuColumns > 1 && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
            const column = current % menuColumns;
            const last = column + Math.floor((items.length - 1 - column) / menuColumns) * menuColumns;
            next = event.key === 'ArrowDown'
                ? items[current + menuColumns] || items[column]
                : items[current - menuColumns] || items[last];
        } else if (event.key === 'ArrowDown' || (menuColumns > 1 && event.key === 'ArrowRight')) {
            next = items[(current + 1) % items.length];
        } else if (event.key === 'ArrowUp' || (menuColumns > 1 && event.key === 'ArrowLeft')) {
            next = items[(current - 1 + items.length) % items.length];
        } else if (event.key === 'Home') next = items[0];
        else if (event.key === 'End') next = items.at(-1);
        else if (event.key === 'Enter' || event.key === ' ') {
            if (current < 0) return;
            event.preventDefault();
            items[current].click();
            return;
        } else return;
        event.preventDefault();
        focusMenuItem(menuRef.current, next);
    };

    return (
        <div className={`toolbar-dropdown ${className}`}>
            <button
                id={triggerId}
                ref={triggerRef}
                type="button"
                className={`toolbar-btn ${buttonClassName}`}
                aria-label={ariaLabel || label}
                aria-description={tooltip ?? (heading && value !== undefined ? label : undefined)}
                data-tooltip={isOpen ? undefined : tooltip}
                aria-busy={busy}
                aria-haspopup="menu"
                aria-expanded={isOpen}
                aria-controls={isOpen ? id : undefined}
                data-value={value === undefined ? undefined : String(value)}
                disabled={disabled}
                onClick={() => updateOpen(!isOpen)}
                onKeyDown={handleTriggerKeyDown}
            >
                {icon && <UiIcon name={icon} size={iconOnly ? 17 : 15} />}
                {!iconOnly && <span className="toolbar-dropdown-label">{displayLabel || label}</span>}
                {trailingIcon ? <UiIcon name={trailingIcon} size={15} /> : !iconOnly && chevron !== false && (
                    chevron ? <UiIcon name="ChevronDown" size={12} /> : <FaIcon name="caret-down" size={9} />
                )}
            </button>
            {typeof document !== 'undefined' && createPortal(
                <MenuSurface
                    id={id}
                    open={isOpen}
                    ref={menuRef}
                    role="menu"
                    aria-label={ariaLabel || label}
                    origin={`${position.placement === 'up' ? 'bottom' : 'top'} ${align === 'end' ? 'right' : 'left'}`}
                    className={`dropdown-menu folder-toolbar-menu dropdown-menu-${position.placement} ${menuClassName}${listMenu ? ' folder-list-menu' : ''}`}
                    style={{
                        position: 'fixed',
                        left: position.left,
                        top: position.top,
                        bottom: 'auto',
                        maxWidth: position.maxWidth,
                        minWidth: position.minWidth,
                        maxHeight: position.maxHeight,
                        '--menu-columns': menuColumns,
                    }}
                    onKeyDown={handleMenuKeyDown}
                >
                    {heading && <div className="folder-list-menu-title" aria-hidden="true">{heading}</div>}
                    {children}
                </MenuSurface>,
                document.body,
            )}
        </div>
    );
}

export function ToolbarSelect({
    id, menuTitle, align, optionIcon,
    label, value, options, onChange, className = '', buttonClassName = '', menuClassName = '', chevron, disabled = false,
}) {
    const [open, setOpen] = useState(false);
    const selected = options.find(option => String(option.value) === String(value));
    return (
        <ToolbarDropdown
            triggerId={id}
            menuTitle={menuTitle}
            align={align}
            className={`toolbar-select ${className}`}
            buttonClassName={buttonClassName}
            menuClassName={menuClassName}
            chevron={chevron}
            buttonLabel={selected?.label || label}
            ariaLabel={label}
            value={value}
            open={open}
            setOpen={setOpen}
            disabled={disabled}
        >
            {options.map(option => (
                <button
                    key={option.value}
                    type="button"
                    role="menuitemradio"
                    tabIndex={-1}
                    aria-checked={option === selected}
                    data-value={String(option.value)}
                    disabled={option.disabled}
                    className={`dropdown-item${option === selected ? ' active' : ''}`}
                    onClick={() => {
                        onChange(option.value);
                        setOpen(false);
                    }}
                >
                    {!menuTitle && <span className="check-mark" aria-hidden="true">
                        {option === selected ? <UiIcon name="Check" size={14} /> : optionIcon && <UiIcon name={optionIcon} size={14} />}
                    </span>}
                    <span className="dropdown-item-label">{option.label}</span>
                    {menuTitle && option === selected && <UiIcon name="Check" size={15} />}
                </button>
            ))}
        </ToolbarDropdown>
    );
}

export default ToolbarDropdown;
