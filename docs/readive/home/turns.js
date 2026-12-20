// Each sheet holds 20 consecutive stages of Readive's page curl in a 5 by 4 grid.
function bindComicTurns(gallery, shots, refresh) {
    const controls = document.getElementById('page-turns');
    const dialog = document.getElementById('full-screen');
    const pan = document.getElementById('pan');
    const large = document.getElementById('large-screen');
    const arrows = document.getElementById('large-turns');
    const buttons = [...controls.querySelectorAll('button'), ...arrows.querySelectorAll('button')];
    const counter = controls.querySelector('span');
    const motion = matchMedia('(prefers-reduced-motion: reduce)');
    const surfaces = new Map();
    const clamp = value => Math.max(0, Math.min(1, value));
    let page = 0;
    let position = 0;
    let gesture;
    let blocked;
    let animation;
    let target;
    let selected;

    function directory(format, index) {
        // Landscape starts with the cover and title page. Portrait starts on the first panel.
        const spread = format === 'pad' || format === 'duo';
        return spread === (index === 0) ? 'home/turns/' : 'home/screens/';
    }

    function draw(progress) {
        position = progress;
        const frame = Math.round(progress * 19);
        for (const [link, surface] of surfaces) {
            if (dialog.open && link !== selected) continue;
            const { sheet, canvas } = surface;
            if (!sheet.naturalWidth || !sheet.complete || surface.last === frame) continue;
            const w = sheet.naturalWidth / 5;
            const h = sheet.naturalHeight / 4;
            if (!surface.context) {
                canvas.width = w;
                canvas.height = h;
                surface.context = canvas.getContext('2d');
            }
            surface.context?.drawImage(sheet, frame % 5 * w, Math.floor(frame / 5) * h, w, h, 0, 0, w, h);
            const parent = dialog.open ? pan : link;
            if (canvas.parentElement !== parent) parent.append(canvas);
            canvas.hidden = !surface.context;
            surface.last = frame;
        }
    }

    function update(active) {
        cancelAnimationFrame(animation);
        animation = undefined;
        target = undefined;
        gesture = undefined;
        controls.hidden = !active;
        gallery.toggleAttribute('data-comic', active);
        if (!active) page = 0;
        position = page;
        arrows.hidden = !active;
        pan.toggleAttribute('data-comic', active);
        if (active && dialog.open && selected) large.src = selected.href;
        for (const button of buttons) {
            const destination = button.dataset.label === 'pageNext' ? 1 : 0;
            button.setAttribute('aria-disabled', String(destination === page));
        }
        const label = (page + 1) + ' / 2';
        if (counter.textContent !== label) counter.textContent = label;
        for (const link of shots) {
            const format = link.dataset.shot === 'duo' ? gallery.dataset.form : link.dataset.shot;
            const current = surfaces.get(link);
            const visible = active && link.getClientRects().length > 0;
            if (current && (!visible || motion.matches || current.format !== format)) {
                current.canvas.remove();
                surfaces.delete(link);
            }
            if (!visible || motion.matches) continue;
            if (surfaces.has(link)) {
                current.canvas.hidden = true;
                current.last = -1;
                continue;
            }
            const canvas = document.createElement('canvas');
            canvas.setAttribute('aria-hidden', 'true');
            canvas.hidden = true;
            link.append(canvas);
            const sheet = new Image();
            sheet.src = 'home/turns/' + format + '-curl.webp';
            const other = new Image();
            other.src = directory(format, 1 - page) + 'all-' + format + '-comic.webp';
            surfaces.set(link, { format, sheet, canvas, other });
        }
    }

    function settle(to) {
        if (controls.hidden || animation !== undefined || gesture) return;
        const start = position;
        const duration = motion.matches ? 0 : Math.abs(to - start) * 560;
        if (!duration) {
            page = to;
            refresh();
            return;
        }
        target = to;
        const began = performance.now();
        function tick(now) {
            const fraction = clamp((now - began) / duration);
            if (fraction < 1 && !motion.matches) {
                draw(start + (to - start) * fraction);
                animation = requestAnimationFrame(tick);
            } else {
                page = to;
                refresh();
            }
        }
        animation = requestAnimationFrame(tick);
    }

    function release(event) {
        if (!gesture || event.pointerId !== gesture.id) return;
        const { dragging, start } = gesture;
        gesture = undefined;
        if (!dragging) return;
        const distance = (event.clientX - start) * (page ? 1 : -1);
        settle(event.type === 'pointerup' && distance > 32 ? 1 - page : page);
    }

    // When enlarged, dragging and arrow keys scroll the image instead of turning pages.
    for (const link of [...shots, pan]) {
        const canTurn = () => !controls.hidden && (link !== pan || !pan.classList.contains('enlarged'));
        link.addEventListener('dragstart', event => {
            if (canTurn()) event.preventDefault();
        });
        link.addEventListener('pointerdown', event => {
            if (!event.isPrimary || event.button !== 0) return;
            blocked = undefined;
            if (!canTurn() || animation !== undefined || gesture) return;
            gesture = {
                id: event.pointerId, start: event.clientX, y: event.clientY,
                width: link.clientWidth, dragging: false
            };
            if (link !== pan) link.setPointerCapture(event.pointerId);
        });
        link.addEventListener('pointermove', event => {
            if (event.pointerId !== gesture?.id) return;
            const dx = event.clientX - gesture.start;
            if (!gesture.dragging) {
                if (Math.abs(dx) < 9) return;
                if (Math.abs(dx) < Math.abs(event.clientY - gesture.y)) {
                    gesture = undefined;
                    return;
                }
                gesture.dragging = true;
                if (link === pan) link.setPointerCapture(event.pointerId);
                blocked = link;
            }
            if (!motion.matches) draw(clamp(page - dx / (gesture.width * .74)));
        });
        for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) {
            link.addEventListener(type, release);
        }
        link.addEventListener('click', event => {
            if (blocked !== link || !event.detail) {
                if (link !== pan) selected = link;
                return;
            }
            event.preventDefault();
            event.stopImmediatePropagation();
            blocked = undefined;
        }, true);
        link.addEventListener('keydown', event => {
            if (!canTurn() || event.altKey || !['ArrowLeft', 'ArrowRight'].includes(event.key)) return;
            event.preventDefault();
            settle(event.key === 'ArrowRight' ? 1 : 0);
        });
    }
    for (const button of buttons) {
        button.addEventListener('click', () => {
            if (button.getAttribute('aria-disabled') !== 'true') settle(1 - page);
        });
    }
    function finish() {
        if (controls.hidden) return;
        if (target !== undefined) page = target;
        refresh();
    }
    motion.addEventListener('change', finish);
    dialog.addEventListener('close', finish);
    return { update, folder: format => directory(format, page) };
}
