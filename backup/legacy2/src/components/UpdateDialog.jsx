import React, { useEffect, useRef } from 'react';
import { useModalAccessibility } from '../hooks/useModalAccessibility';
import { UiIcon } from './UiIcon';
import { updateErrorMessage } from '../updatePolicy';
import './UpdateDialog.css';

export function UpdateDialog({ request, t, onAnswer }) {
    const { info, phase, error } = request;
    const busy = phase === 'preparing';
    const waiting = phase === 'waiting';
    const dismiss = () => { if (!busy) onAnswer(request.defaultChoice); };
    const dialog = useModalAccessibility(true, dismiss);
    const cancel = useRef(null);
    useEffect(() => {
        if (busy) dialog.current?.focus();
        else cancel.current?.focus();
    }, [phase, dialog]);
    const description = busy
        ? t('workspace.updateBusy')
        : waiting ? t('workspace.updateWaiting')
            : info.available ? t('msg_update_install_prompt', [info.latestVersion]) : t('msg_update_prompt');
    return (
        <div className="update-backdrop" onClick={event => { if (event.target === event.currentTarget) dismiss(); }}>
            <div ref={dialog} className="update-window" role="dialog" aria-modal="true" tabIndex={-1}
                aria-labelledby="update-title" aria-describedby="update-description">
                <header>
                    <h2 id="update-title">{t('msg_update_prompt_title')}</h2>
                    {!busy && <button type="button" className="ui-icon-button" onClick={dismiss} aria-label={t('btn_close')}>
                        <UiIcon name="X" />
                    </button>}
                </header>
                <section>
                    <div className="update-version">
                        <span><UiIcon name={error ? 'AlertCircle' : info.available ? 'Download' : 'History'} size={22} /></span>
                        <strong>BookManager</strong>
                        <div>
                            {request.version || '–'}
                            {info.available && <><UiIcon name="ArrowRight" size={14} /><b>{info.latestVersion}</b></>}
                        </div>
                    </div>
                    <p id="update-description" role="status">{description}</p>
                    {busy && <progress aria-label={description} />}
                    {error && <p role="alert">{info.available
                        ? updateErrorMessage(error, t) : t('viewer.link.open_external_failed')}</p>}
                </section>
                {!busy && (
                    <footer>
                        <button type="button" className="btn btn-secondary" ref={cancel} data-initial-focus="" onClick={dismiss}>
                            {t(waiting ? 'btn_close' : 'workspace.updateLater')}
                        </button>
                        {!waiting && <button type="button" className="btn btn-primary" onClick={() => onAnswer('yes')}>
                            {t(info.available ? 'workspace.updateStart' : 'workspace.releaseOpen')}
                        </button>}
                    </footer>
                )}
            </div>
        </div>
    );
}
