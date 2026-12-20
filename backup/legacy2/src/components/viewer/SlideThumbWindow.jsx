import React, { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { motion, useIsPresent } from 'motion/react';
import { buildComicSlideThumbGroups, buildSlideThumbGroups, slideThumbLayout } from '../../viewerComicSlideThumbs';

const OVERSCAN_GROUPS = 4;

function groupAt(count, startAt, position) {
    let low = 0;
    let high = count;
    while (low + 1 < high) {
        const middle = Math.floor((low + high) / 2);
        if (startAt(middle) <= position) low = middle;
        else high = middle;
    }
    return low;
}

export default function SlideThumbWindow({ pageCount, items, comic, spread, getStepSizeForIndex, pageIndex, direction, renderGroup, reducedMotion }) {
    const trackRef = useRef(null);
    const lastTarget = useRef(null);
    const present = useIsPresent();
    const [range, setRange] = useState({ first: 0, end: 0, offset: 0 });
    const layout = useMemo(() => slideThumbLayout(pageCount, spread, getStepSizeForIndex), [pageCount, spread, getStepSizeForIndex]);

    useLayoutEffect(() => {
        const { count, pageAt } = layout;
        if (!present || !count) {
            lastTarget.current = null;
            return;
        }
        const track = trackRef.current;
        const strip = track.parentElement;
        const style = getComputedStyle(strip);
        const singleWidth = parseFloat(style.getPropertyValue('--viewer-slide-thumb-width'));
        const spreadWidth = parseFloat(style.getPropertyValue('--viewer-slide-spread-width'));
        const gap = parseFloat(style.columnGap);
        const padding = parseFloat(style.paddingInlineStart);
        const sign = direction === 'rtl' ? -1 : 1;
        // Each extra page before a group adds the width difference of one spread.
        const offsetAt = index => index * (singleWidth + gap) + (pageAt(index) - index) * (spreadWidth - singleWidth);
        track.style.width = `${offsetAt(count) - gap}px`;
        const active = groupAt(count, pageAt, pageIndex);
        const center = padding + (offsetAt(active) + offsetAt(active + 1) - gap) / 2;
        const target = `${pageIndex}:${direction}:${spread}`;
        const update = () => {
            const left = sign * strip.scrollLeft - padding;
            const first = Math.max(0, groupAt(count, offsetAt, left) - OVERSCAN_GROUPS);
            const end = Math.min(count, groupAt(count, offsetAt, left + strip.clientWidth) + 1 + OVERSCAN_GROUPS);
            const offset = offsetAt(first);
            setRange(previous => previous.first === first && previous.end === end && previous.offset === offset
                ? previous : { first, end, offset });
        };
        const align = () => {
            // Preserve manual browsing while the window or newly measured spreads change size.
            const previous = lastTarget.current;
            if (previous?.target !== target || Math.abs(strip.scrollLeft - previous.left) < 1) {
                strip.scrollLeft = sign * (center - strip.clientWidth / 2);
                lastTarget.current = { target, left: strip.scrollLeft };
            }
            update();
        };
        align();
        strip.addEventListener('scroll', update, { passive: true });
        const observer = new ResizeObserver(align);
        observer.observe(strip);
        return () => {
            strip.removeEventListener('scroll', update);
            observer.disconnect();
        };
    }, [direction, layout, pageIndex, present, spread]);

    const windowOptions = { layout, first: range.first, end: range.end, readingDirection: direction };
    const groups = comic
        ? buildComicSlideThumbGroups({ ...windowOptions, pages: items })
        : buildSlideThumbGroups({ ...windowOptions, items });
    return (
        <motion.div
            ref={trackRef}
            className="viewer-slide-track"
            style={{ paddingInlineStart: range.offset }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: reducedMotion ? 0 : 0.12 }}
        >
            {groups.map(renderGroup)}
        </motion.div>
    );
}
