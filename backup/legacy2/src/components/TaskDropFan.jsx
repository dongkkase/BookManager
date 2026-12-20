import React, { useEffect, useRef, useState } from 'react';
import { motion } from 'motion/react';
import { useReducedMotion } from '../hooks/useReducedMotion';
import { JOB_TABS } from '../workspaceCommands';
import { UiIcon } from './UiIcon';
import organizer from '../images/drop/organizer.svg';
import renamer from '../images/drop/renamer.svg';
import metadata from '../images/drop/meta.svg';

const art = { organizer, renamer, metadata };

export function TaskDropFan({ snapshot, tabs, onDrop, onClose, t }) {
    const [target, setTarget] = useState('');
    const handled = useRef(false);
    const reduced = useReducedMotion();

    useEffect(() => {
        const escape = event => { if (event.key === 'Escape') onClose(); };
        const leave = event => {
            if (!event.relatedTarget && (event.clientX <= 0 || event.clientY <= 0
                || event.clientX >= window.innerWidth || event.clientY >= window.innerHeight)) onClose();
        };
        // Chromium cancels the source pointer stream when it takes over a native drag.
        let started = false;
        const over = () => { started = true; };
        const cancel = event => { if (started || !event.isTrusted) onClose(); };
        const events = ['blur', 'dragend', 'drop'];
        window.addEventListener('dragover', over, true);
        window.addEventListener('pointercancel', cancel);
        events.forEach(name => window.addEventListener(name, onClose));
        window.addEventListener('keydown', escape, true);
        window.addEventListener('dragleave', leave);
        return () => {
            events.forEach(name => window.removeEventListener(name, onClose));
            window.removeEventListener('dragover', over, true);
            window.removeEventListener('pointercancel', cancel);
            window.removeEventListener('keydown', escape, true);
            window.removeEventListener('dragleave', leave);
        };
    }, [onClose]);

    return (
        <div className="workspace-fan" role="group" aria-label={t('workspace.fan')}>
            {JOB_TABS.map((id, index) => {
                const count = snapshot[id].length;
                const active = count > 0 && target === id;
                const side = index - 1;
                const status = !count ? 'fanBlocked' : active ? 'fanAccept'
                    : count === snapshot.count ? 'fanCount' : 'fanPartial';
                const enter = event => {
                    event.preventDefault();
                    event.stopPropagation();
                    event.dataTransfer.dropEffect = count ? 'copy' : 'none';
                    setTarget(id);
                };
                return (
                    <div key={id} data-receive={id} data-active={active || undefined} aria-disabled={!count}
                        onDragEnter={enter} onDragOver={enter} onDragLeave={() => setTarget('')}
                        onDrop={event => {
                            event.preventDefault();
                            event.stopPropagation();
                            if (handled.current) return;
                            handled.current = true;
                            if (count) onDrop(id, event.dataTransfer, snapshot[id]);
                            onClose();
                        }}>
                        <motion.div className="workspace-fan-card" initial={reduced ? false : {
                            x: -side * 150, y: 125, rotate: -side * 23, scale: .74, opacity: 0,
                        }} animate={{
                            x: 0, y: active && !reduced ? -17 : 0, rotate: 0,
                            scale: active && !reduced ? 1.045 : 1, opacity: 1,
                        }} transition={{ duration: reduced ? 0 : .31, ease: [.19, .86, .33, 1.08] }}>
                            <div><kbd>F{index + 1}</kbd><UiIcon name={count ? 'Download' : 'X'} /></div>
                            <img draggable={false} alt="" src={art[id]} />
                            <strong>{tabs.find(tab => tab.id === id).label}</strong>
                            <span>{t('workspace.' + status, [count.toLocaleString(), snapshot.count.toLocaleString()])}</span>
                        </motion.div>
                    </div>
                );
            })}
        </div>
    );
}
