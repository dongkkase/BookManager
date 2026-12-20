(() => {
    for (const dialog of document.querySelectorAll('dialog')) {
        dialog.addEventListener('click', event => {
            if (event.target !== dialog) return;
            const rect = dialog.getBoundingClientRect();
            if (event.clientX < rect.left || event.clientX > rect.right ||
                event.clientY < rect.top || event.clientY > rect.bottom) dialog.close();
        });
    }

    const dialog = document.getElementById('full-screen');
    if (!dialog.showModal) return;

    const pan = document.getElementById('pan');
    const magnify = document.getElementById('magnify');
    const large = document.getElementById('large-screen');
    const title = document.getElementById('view-title');
    let focusX = 0;
    let focusY = 0;

    function setZoom(enlarged) {
        magnify.setAttribute('aria-pressed', String(enlarged));
        pan.classList.toggle('enlarged', enlarged);
        pan.scrollTo(
            enlarged ? large.clientWidth * focusX - pan.clientWidth / 2 : 0,
            enlarged ? large.clientHeight * focusY - pan.clientHeight / 2 : 0
        );
    }
    const toggleZoom = () => setZoom(!pan.classList.contains('enlarged'));
    magnify.addEventListener('click', toggleZoom);
    large.addEventListener('click', toggleZoom);

    for (const link of document.querySelectorAll('a[data-screen]')) {
        link.setAttribute('aria-haspopup', 'dialog');
        link.addEventListener('click', event => {
            if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
            event.preventDefault();
            const description = link.querySelector('img').alt;
            title.textContent = link.dataset.screen || description;
            [focusX, focusY] = (link.dataset.focus || '0 0').split(' ').map(Number);
            large.alt = link.dataset.screen ? description : '';
            large.src = link.href;
            dialog.showModal();
            setZoom(pan.clientWidth < 900);
        });
    }
})();
