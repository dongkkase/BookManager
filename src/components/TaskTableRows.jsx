import React from 'react';

// Keep edited rows in a flat keyed list. A wheel scroll must not recreate the active input.
export function TaskTableRows({ items, rows, columns, children }) {
    const { start, end, pinned = -1, view } = rows;
    const result = [];
    let offset = 0;
    function spacer(index) {
        if (index <= offset) return;
        result.push(<tr key={'task-gap-' + offset} aria-hidden="true" className="task-table-gap">
            <td colSpan={columns} style={{ height: (index - offset) * view.unit }} />
        </tr>);
    }
    function append(index) {
        spacer(index);
        result.push(children(items[index], index));
        offset = index + 1;
    }
    if (pinned >= 0 && pinned < start) append(pinned);
    for (let index = start; index < end; index++) append(index);
    if (pinned >= end && pinned < items.length) append(pinned);
    spacer(items.length);
    return result;
}
