export function createToolbarState(items = [], isChecked = item => Boolean(item?.checked)) {
    const totalCount = items.length;
    const checkedCount = items.filter(isChecked).length;

    return {
        totalCount,
        checkedCount,
        hasItems: totalCount > 0,
        allChecked: totalCount === 0 || checkedCount === totalCount,
    };
}

export function checkAllButtonState({ hasItems, allChecked, checkedCount }) {
    const checked = hasItems && allChecked;
    const mixed = !checked && checkedCount > 0;
    return {
        pressed: mixed ? 'mixed' : checked,
        icon: mixed ? 'SquareMinus' : checked ? 'SquareCheck' : 'Square',
        labelKey: checked ? 'workspace.uncheckAll' : 'workspace.checkAll',
        targetChecked: !checked,
    };
}

export function emitToolbarState(tabId, state) {
    window.dispatchEvent(new CustomEvent('bookmanager:toolbar-state', {
        detail: { tabId, ...state },
    }));
}
