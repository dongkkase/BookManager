export const find = selector => document.querySelector(selector);
export const wait = (ms = 50) => new Promise(resolve => setTimeout(resolve, ms));

export function check(value, message) {
    if (!value) throw new Error(message);
}

export async function until(condition, label, timeout = 5000) {
    const start = performance.now();
    do {
        const value = condition();
        if (value) return value;
        await wait(20);
    } while (performance.now() - start < timeout);
    throw new Error(`${label}\n${document.body.innerText.slice(-500)}`);
}

export async function click(selector) {
    const node = await until(() => find(selector), selector);
    check(!node.matches(':disabled'), selector + ' disabled');
    node.click();
    await wait();
}

export async function fill(selector, value) {
    const node = await until(() => find(selector), selector);
    const { set } = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(node), 'value');
    node.focus();
    set.call(node, value);
    node.dispatchEvent(new Event('input', { bubbles: true }));
    node.dispatchEvent(new Event('change', { bubbles: true }));
    await wait();
}

export function press(node, key, extra) {
    node.dispatchEvent(new KeyboardEvent('keydown', { key, cancelable: true, bubbles: true, ...extra }));
}
