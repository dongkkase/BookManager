window.homeMotion = (() => {
    const root = document.documentElement;
    const preference = matchMedia('(prefers-reduced-motion: reduce)');
    const active = new Map();
    const ease = [.2, .75, .25, 1];
    const navigation = document.createElement('style');
    navigation.textContent = '@view-transition { navigation: auto; }';
    let observer;

    function syncPreference() {
        root.dataset.motion = preference.matches ? 'reduced' : 'full';
        if (!preference.matches) {
            document.head.append(navigation);
            return;
        }
        navigation.remove();
        observer?.disconnect();
        for (const animation of active.values()) animation.complete();
        document.querySelector('.illustration')?.classList.remove('twinkle');
        document.querySelector('.jackets')?.classList.remove('spread');
        for (const button of document.querySelectorAll('[data-view]')) button.style.removeProperty('--from-tab');
    }
    syncPreference();
    preference.addEventListener('change', syncPreference);

    function enabled() {
        return !preference.matches && !!window.Motion?.animate && !!Element.prototype.animate;
    }

    function animate(element, frames, options) {
        if (!enabled() || element.matches(':focus-within')) return;
        active.get(element)?.complete();
        const animation = Motion.animate(element, frames, { ease, duration: .44, ...options });
        active.set(element, animation);
        animation.finished.then(() => {
            if (active.get(element) !== animation) return;
            active.delete(element);
            for (const property of Object.keys(frames)) element.style.removeProperty(property);
        });
        return animation.finished;
    }

    function reveal(element, delay = 0) {
        animate(element, {
            opacity: [0, 1],
            transform: ['translateY(16px)', 'translateY(0px)']
        }, { delay });
    }

    function introduce() {
        if (!enabled()) return;
        const intro = document.querySelectorAll('#headline > *, #pitch, .actions, .availability, .guide-intro > *');
        if (!location.hash && scrollY < 10) {
            intro.forEach((element, index) => reveal(element, index * .06));
        }
        if (!window.IntersectionObserver) return;
        observer = new IntersectionObserver(entries => {
            for (const { target, isIntersecting } of entries) {
                if (!isIntersecting) continue;
                observer.unobserve(target);
                if (target.matches('.jackets')) {
                    target.classList.add('spread');
                } else if (target.matches('.illustration')) {
                    target.classList.add('twinkle');
                    animate(target, {
                        opacity: [0, 1],
                        transform: ['translateY(14px) scale(.96)', 'translateY(0px) scale(1)']
                    }, { duration: .7, delay: .08 });
                } else {
                    reveal(target, target.matches('#faq, .collection > :last-child') ? .08 : 0);
                }
            }
        });
        for (const section of document.querySelectorAll('.illustration, .preview figure, .collection > *, .help > section, .guide figure, .download-panel')) {
            observer.observe(section);
        }
    }
    document.addEventListener('DOMContentLoaded', introduce, { once: true });
    document.addEventListener('focusin', event => {
        for (const [element, animation] of active) {
            if (element.contains(event.target)) animation.complete();
        }
    });

    return { enabled, animate };
})();
