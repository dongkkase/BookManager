(() => {
    const dialog = document.getElementById('tour');
    const watch = document.getElementById('watch');
    const player = document.getElementById('player');
    const alternative = document.getElementById('local-video');
    const youtubeLink = document.getElementById('youtube-link');
    const youtubeId = '2Ytmb4131aw';
    if (!dialog.showModal) return;

    function playLocal() {
        const video = document.createElement('video');
        video.src = watch.href;
        video.poster = 'home/tour.jpg';
        video.controls = true;
        video.playsInline = true;
        video.setAttribute('aria-label', watch.textContent.trim());
        for (const [code, label] of [['en', 'English'], ['ko', '한국어']]) {
            const captions = document.createElement('track');
            captions.kind = 'captions';
            captions.srclang = code;
            captions.label = label;
            captions.src = 'home/tour.' + code + '.vtt';
            video.append(captions);
        }
        player.replaceChildren(video);
        alternative.hidden = true;
        video.play().catch(() => {});
    }

    watch.addEventListener('click', event => {
        if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
        event.preventDefault();
        dialog.showModal();
        if (!youtubeId || location.protocol === 'file:') {
            playLocal();
            return;
        }
        const frame = document.createElement('iframe');
        frame.title = watch.textContent.trim();
        frame.referrerPolicy = 'strict-origin-when-cross-origin';
        frame.allow = 'autoplay; encrypted-media; picture-in-picture; fullscreen';
        frame.allowFullscreen = true;
        frame.src = 'https://www.youtube-nocookie.com/embed/' + youtubeId + '?autoplay=1&playsinline=1&rel=0';
        player.replaceChildren(frame);
        youtubeLink.href = 'https://www.youtube.com/watch?v=' + youtubeId;
        alternative.hidden = false;
        dialog.querySelector('.alternatives').hidden = false;
    });
    alternative.addEventListener('click', playLocal);
    dialog.addEventListener('close', () => {
        player.querySelector('video')?.pause();
        player.replaceChildren();
    });
})();
