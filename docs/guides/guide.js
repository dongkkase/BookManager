(() => {
    const platform = homePreferences.platform(navigator);
    if (platform) {
        const archive = platform === 'mac' ? 'BookManager-mac.zip' : 'BookManager-win.zip';
        for (const link of document.querySelectorAll('[data-download]')) {
            link.href += '/download/' + archive;
        }
    }

    const links = [...document.querySelectorAll('.toc a')];
    const sections = links.map(link => document.getElementById(link.hash.slice(1)));
    let current;
    function highlightSection() {
        const line = Math.min(innerHeight * .3, 220);
        const index = sections.findIndex(section => section.getBoundingClientRect().bottom > line);
        const next = links[index];
        if (next === current) return;
        current?.removeAttribute('aria-current');
        next?.setAttribute('aria-current', 'location');
        current = next;
    }
    highlightSection();
    window.addEventListener('scroll', highlightSection, { passive: true });
    window.addEventListener('resize', highlightSection);
})();
