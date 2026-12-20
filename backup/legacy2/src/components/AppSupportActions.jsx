import React, { useEffect, useRef, useState } from 'react';
import { GITHUB_URL, READIVE_APP_STORE_URL, READIVE_GOOGLE_PLAY_URL, SPONSOR_URL } from '../appShell';
import { useReducedMotion } from '../hooks/useReducedMotion';
import { FaIcon } from './FaIcon';
import '../styles/AppSupportActions.css';

/*! Derived from Font Awesome Free 7.3.1 by @fontawesome - https://fontawesome.com License - https://fontawesome.com/license/free Copyright 2026 Fonticons, Inc. */
const MUG_HEART_PATH = 'M184 48C170.7 48 160 58.7 160 72C160 110.9 183.4 131.4 199.1 145.1L200.2 146.1C216.5 160.4 224 167.9 224 184C224 197.3 234.7 208 248 208C261.3 208 272 197.3 272 184C272 145.1 248.6 124.6 232.9 110.9L231.8 109.9C215.5 95.7 208 88.1 208 72C208 58.7 197.3 48 184 48zM128 256C110.3 256 96 270.3 96 288L96 480C96 533 139 576 192 576L384 576C425.8 576 461.4 549.3 474.5 512L480 512C550.7 512 608 454.7 608 384C608 313.3 550.7 256 480 256L128 256zM480 448L480 320C515.3 320 544 348.7 544 384C544 419.3 515.3 448 480 448zM320 72C320 58.7 309.3 48 296 48C282.7 48 272 58.7 272 72C272 110.9 295.4 131.4 311.1 145.1L312.2 146.1C328.5 160.4 336 167.9 336 184C336 197.3 346.7 208 360 208C373.3 208 384 197.3 384 184C384 145.1 360.6 124.6 344.9 110.9L343.8 109.9C327.5 95.7 320 88.1 320 72z M 282 348.44 L 288 356.72 L 294 348.44 C 304 334.6 320.08 326.4 337.16 326.4 C 366.56 326.4 390.4 350.24 390.4 379.64 L 390.4 380.68 C 390.4 425.56 334.44 477.68 305.24 499.96 C 300.28 503.72 294.2 505.6 288 505.6 C 281.8 505.6 275.68 503.76 270.76 499.96 C 241.56 477.68 185.6 425.56 185.6 380.68 L 185.6 379.64 C 185.6 350.24 209.44 326.4 238.84 326.4 C 255.92 326.4 272 334.6 282 348.44 z';

const SUPPORT_PULSE_INTERVAL = 10_000;
const SUPPORT_PULSE_DURATION = 1000;

function isVisible(element) {
    if (element.closest('[hidden], [aria-hidden="true"]')) return false;
    return element.checkVisibility?.({ checkOpacity: true, checkVisibilityCSS: true })
        ?? (element.getClientRects().length > 0 && getComputedStyle(element).visibility === 'visible');
}

function SupportButtonVisual({ children }) {
    return (
        <span className="app-support-button-visual" aria-hidden="true">
            <span className="app-support-button-icon">{children}</span>
            <span className="app-support-button-burst" />
        </span>
    );
}

export function AppSupportActions({ t, showToast }) {
    const actionsRef = useRef(null);
    const reducedMotion = useReducedMotion();
    const [pulse, setPulse] = useState(null);

    useEffect(() => {
        if (reducedMotion) {
            setPulse(null);
            return;
        }
        let next = 'star';
        let reset;
        const interval = window.setInterval(() => {
            const actions = actionsRef.current;
            if (!actions || document.hidden || actions.closest('[inert]') || !isVisible(actions)) return;
            if (actions.matches(':hover') || actions.querySelector(':focus-visible')) return;
            const layers = document.querySelectorAll('dialog[open], .menu-surface, .ui-palette-menu, [aria-modal="true"]');
            if (Array.from(layers).some(isVisible)) return;
            setPulse(next);
            next = next === 'star' ? 'sponsor' : 'star';
            reset = window.setTimeout(() => setPulse(null), SUPPORT_PULSE_DURATION);
        }, SUPPORT_PULSE_INTERVAL);
        return () => {
            window.clearInterval(interval);
            window.clearTimeout(reset);
        };
    }, [reducedMotion]);

    const openExternal = async (url, options) => {
        try {
            if (!window.electronAPI?.openExternal) throw new Error('External link handler unavailable');
            await window.electronAPI.openExternal(url, options);
        } catch {
            showToast?.(t('viewer.link.open_external_failed'));
        }
    };

    return (
        <div
            ref={actionsRef}
            className="app-support-actions"
            role="group"
            aria-label={t('support.actions')}
            onPointerEnter={() => setPulse(null)}
            onFocus={() => setPulse(null)}
        >
            <button
                type="button"
                className="app-support-button app-support-star"
                aria-label={t('support.github')}
                data-tooltip={t('support.star_description')}
                data-pulse={pulse === 'star' || undefined}
                onClick={() => openExternal(GITHUB_URL)}
            >
                <SupportButtonVisual><FaIcon name="star" size={16} /></SupportButtonVisual>
                <span className="app-support-label">{t('support.star_label')}</span>
            </button>
            <button
                type="button"
                className="app-support-button app-support-sponsor"
                aria-label={t('support.sponsor')}
                data-tooltip={t('support.sponsor_description')}
                data-pulse={pulse === 'sponsor' || undefined}
                onClick={() => openExternal(SPONSOR_URL)}
            >
                <SupportButtonVisual>
                    <svg className="app-support-mug" viewBox="0 0 640 640" aria-hidden="true" focusable="false">
                        <path fillRule="evenodd" d={MUG_HEART_PATH} />
                    </svg>
                </SupportButtonVisual>
                <span className="app-support-label">{t('support.sponsor')}</span>
            </button>
            <span className="app-support-divider" aria-hidden="true" />
            <button
                type="button"
                className="app-support-button app-support-apple"
                aria-label={t('support.ios')}
                data-tooltip={t('support.ios_description')}
                onClick={() => openExternal(READIVE_APP_STORE_URL, { browser: true })}
            >
                <FaIcon name="apple" size={18} />
            </button>
            <button
                type="button"
                className="app-support-button app-support-android"
                aria-label={t('support.android')}
                data-tooltip={t('support.android_description')}
                onClick={() => openExternal(READIVE_GOOGLE_PLAY_URL, { browser: true })}
            >
                <FaIcon name="android" size={18} />
            </button>
        </div>
    );
}
