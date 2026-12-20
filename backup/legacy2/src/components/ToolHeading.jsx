import { createContext, useContext } from 'react';
import { createPortal } from 'react-dom';

// Keep Back and Help owned by the tool, even when its title shares the file toolbar.
export const ToolHeadingHost = createContext(null);

export function useToolHeading() {
    const host = useContext(ToolHeadingHost);
    return node => host ? createPortal(node, host) : node;
}
