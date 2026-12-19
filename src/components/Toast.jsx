import React, { useEffect } from 'react';
import { motion } from 'motion/react';
import { useReducedMotion } from '../hooks/useReducedMotion';
import { resolveToastMessage, resolveToastTone } from '../toastPolicy';
import { UiIcon } from './UiIcon';
import '../styles/Toast.css';

const ICONS = { info: 'Info', success: 'Check', warning: 'AlertTriangle', error: 'AlertCircle' };

export function Toast({ toast, onClose, t, viewer = false }) {
    const reduced = useReducedMotion();
    useEffect(() => {
        if (!toast) return undefined;
        const timer = window.setTimeout(() => onClose(null), toast.duration || 2500);
        return () => window.clearTimeout(timer);
    }, [onClose, toast]);

    const message = resolveToastMessage(toast, t);
    const tone = resolveToastTone(toast);
    const duration = (toast?.duration || 2500) / 1000;
    const fade = Math.min(0.16 / duration, 0.25);
    const className = viewer ? 'viewer-toast' : 'app-toast';

    return (
        <div className={`${className}-layer`} aria-live="polite" aria-atomic="true">
            {message && (
                <motion.div className={className} key={toast.id} role="status" data-tone={tone}
                    initial={reduced ? false : { opacity: 0, y: 6 }}
                    animate={reduced ? { opacity: 1, y: 0 } : { opacity: [0, 1, 1, 0], y: [6, 0, 0, 3] }}
                    transition={reduced ? { duration: 0 } : { duration, times: [0, fade, 1 - fade, 1], ease: ['easeOut', 'linear', 'easeIn'] }}>
                    <span className="toast-symbol"><UiIcon name={ICONS[tone]} size={17} /></span>
                    <span className="toast-message">{message}</span>
                </motion.div>
            )}
        </div>
    );
}
