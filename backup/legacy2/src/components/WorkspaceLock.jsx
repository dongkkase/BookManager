import React, { useLayoutEffect, useRef, useState } from 'react';
import { canCancelWork, workProgress } from '../appLockState';
import { UiIcon } from './UiIcon';

export function WorkspaceLock({ children, t, tab, status, onCancel, returnFocus }) {
    const dialog = useRef(null);
    const requested = useRef(null);
    const [cancelState, setCancelState] = useState('idle');
    const pending = cancelState === 'waiting' || status.phase === 'cancelling';
    const percent = workProgress(status);

    useLayoutEffect(() => {
        const node = dialog.current;
        const previous = document.activeElement === document.body ? returnFocus?.target : document.activeElement;
        const library = returnFocus?.library || previous?.closest('.library-list-item')?.querySelector('.library-list-main');
        node.showModal();
        const stopDrop = event => {
            event.preventDefault();
            event.stopImmediatePropagation();
            if (event.dataTransfer) event.dataTransfer.dropEffect = 'none';
        };
        const suppress = event => {
            if (event.key === 'Tab' || node.contains(event.target) && [' ', 'Enter'].includes(event.key)) return;
            event.preventDefault();
            event.stopImmediatePropagation();
        };
        window.addEventListener('dragover', stopDrop, true);
        window.addEventListener('drop', stopDrop, true);
        window.addEventListener('keydown', suppress, true);
        return () => {
            window.removeEventListener('dragover', stopDrop, true);
            window.removeEventListener('drop', stopDrop, true);
            window.removeEventListener('keydown', suppress, true);
            node.close();
            window.requestAnimationFrame(() => {
                if (document.activeElement !== document.body || document.querySelector('.workspace-lock, dialog[open]')) return;
                const target = [previous, library, document.querySelector('.workspace-header .tab-item.active')].find(element =>
                    element?.isConnected && !element.closest('[inert], [hidden], :disabled') && element.getClientRects().length);
                target?.focus({ preventScroll: true });
            });
        };
    }, []);

    useLayoutEffect(() => {
        setCancelState('idle');
        return () => { requested.current = null; };
    }, [tab, status.requestId]);

    const cancel = async () => {
        if (requested.current || !canCancelWork(tab, status)) return;
        const request = {};
        requested.current = request;
        setCancelState('waiting');
        try {
            await onCancel();
        } catch {
            if (requested.current !== request) return;
            requested.current = null;
            setCancelState('failed');
        }
    };

    return (
        <dialog ref={dialog} className="workspace-lock" aria-label={t('msg_processing_overlay')}
            onCancel={event => event.preventDefault()}>
            {children}
            <div className="workspace-progress">
                <div className="workspace-meter" role="progressbar" aria-label={t('msg_processing_overlay')}
                    aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent ?? undefined}>
                    <span style={percent === null ? undefined : { width: percent + '%' }} />
                </div>
                {percent !== null && <strong>{percent}%</strong>}
                {(pending || canCancelWork(tab, status)) && (
                    <button type="button" className="ui-button" disabled={pending} onClick={cancel}>
                        <UiIcon name="Square" size={12} />
                        {pending ? t('cancel_wait') : t('cancel_btn')}
                    </button>
                )}
            </div>
            {cancelState === 'failed' && !pending && <div className="workspace-stop-error" role="alert">
                {t('workspace.stopFailed')}
            </div>}
        </dialog>
    );
}
